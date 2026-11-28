//! Desktop entries (.desktop files) as the Desktop Entry Specification has them: the group
//! [Desktop Entry] of an application, its localized keys (Name[pl_PL], Name[pl], Name), its
//! escapes (\s \n \t \r \\) and lists ("a;b;", "\;" inside a value).

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    /// "org.kde.kate.desktop": the path below applications/ with "/" as "-"
    pub id: String,
    /// The file it was read from
    pub file: String,
    pub name: String,
    pub generic_name: String,
    pub comment: String,
    pub icon: String,
    pub exec: String,
    pub try_exec: String,
    /// Path=: the working directory
    pub path: String,
    pub terminal: bool,
    pub no_display: bool,
    /// Hidden=true: the entry is deleted (it still hides entries of the same id below it)
    pub hidden: bool,
    pub only_show_in: Vec<String>,
    pub not_show_in: Vec<String>,
    pub categories: Vec<String>,
    pub keywords: Vec<String>,
    pub mime_types: Vec<String>,
    pub startup_wm_class: String,
}

impl DesktopEntry {
    /// Exec= has a place for files or URLs
    pub fn takes_files(&self) -> bool {
        crate::launch::split_exec(&self.exec).iter().any(|w| matches!(w.as_str(), "%f" | "%F" | "%u" | "%U"))
    }

    /// Shown in a session of these desktops (XDG_CURRENT_DESKTOP)
    pub fn shown_in(&self, desktops: &[String]) -> bool {
        let any = |list: &[String]| list.iter().any(|d| desktops.iter().any(|c| c.eq_ignore_ascii_case(d)));
        if !self.only_show_in.is_empty() && !any(&self.only_show_in) {
            return false;
        }
        !any(&self.not_show_in)
    }
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// "a;b\;c;" → ["a", "b;c"]
fn list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut item = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(';') => item.push(';'),
                Some(other) => {
                    item.push('\\');
                    item.push(other);
                }
                None => {}
            },
            ';' => items.push(unescape(&std::mem::take(&mut item))),
            other => item.push(other),
        }
    }
    if !item.is_empty() {
        items.push(unescape(&item));
    }
    items.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

/// An application's entry; None for anything else (a link, a folder, a broken file)
pub fn parse(id: &str, file: &str, text: &str, languages: &[String]) -> Option<DesktopEntry> {
    // key → (best language rank, value); rank 0 is the most wanted language, usize::MAX unlocalized
    let mut values: std::collections::HashMap<&str, (usize, &str)> = std::collections::HashMap::new();
    let mut in_group = false;
    let mut seen_group = false;
    for line in text.lines() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            if seen_group && in_group {
                break; // the main group is the first one; actions come after it
            }
            in_group = line.trim_end() == "[Desktop Entry]";
            seen_group = true;
            continue;
        }
        if !in_group {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim_end();
        let value = value.trim_start();
        let (key, rank) = match key.split_once('[') {
            Some((base, rest)) => {
                let locale = rest.trim_end_matches(']');
                match languages.iter().position(|l| l == locale) {
                    Some(rank) => (base, rank),
                    None => continue,
                }
            }
            None => (key, usize::MAX),
        };
        match values.get(key) {
            Some((best, _)) if *best <= rank => {}
            _ => {
                values.insert(key, (rank, value));
            }
        }
    }
    let get = |key: &str| values.get(key).map(|(_, v)| unescape(v)).unwrap_or_default();
    let get_list = |key: &str| values.get(key).map(|(_, v)| list(v)).unwrap_or_default();
    let get_bool = |key: &str| values.get(key).is_some_and(|(_, v)| v.trim() == "true");
    if get("Type") != "Application" {
        return None;
    }
    Some(DesktopEntry {
        id: id.to_string(),
        file: file.to_string(),
        name: get("Name"),
        generic_name: get("GenericName"),
        comment: get("Comment"),
        icon: get("Icon"),
        exec: get("Exec"),
        try_exec: get("TryExec"),
        path: get("Path"),
        terminal: get_bool("Terminal"),
        no_display: get_bool("NoDisplay"),
        hidden: get_bool("Hidden"),
        only_show_in: get_list("OnlyShowIn"),
        not_show_in: get_list("NotShowIn"),
        categories: get_list("Categories"),
        keywords: get_list("Keywords"),
        mime_types: get_list("MimeType"),
        startup_wm_class: get("StartupWMClass"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KATE: &str = "# A comment\n\
        [Desktop Entry]\n\
        Type=Application\n\
        Name=Kate\n\
        Name[pl]=Kate (pl)\n\
        Name[de]=Kate (de)\n\
        GenericName=Text Editor\n\
        GenericName[pl_PL]=Edytor tekstu\n\
        Comment=Edit\\stext\\nfiles\n\
        Icon=kate\n\
        Exec=kate -b %U\n\
        MimeType=text/plain;text/x-c\\;odd;\n\
        Categories=Qt;KDE;Utility;TextEditor;\n\
        Keywords[pl]=tekst;edytor;\n\
        NotShowIn=GNOME;\n\
        \n\
        [Desktop Action new]\n\
        Name=New window\n\
        Exec=kate -n\n";

    #[test]
    fn an_application() {
        let languages = vec!["pl_PL".to_string(), "pl".to_string()];
        let entry = parse("org.kde.kate.desktop", "/x", KATE, &languages).unwrap();
        assert_eq!(entry.name, "Kate (pl)");
        assert_eq!(entry.generic_name, "Edytor tekstu");
        assert_eq!(entry.comment, "Edit text\nfiles");
        assert_eq!(entry.exec, "kate -b %U"); // an action's Exec= does not replace it
        assert_eq!(entry.mime_types, ["text/plain", "text/x-c;odd"]);
        assert_eq!(entry.categories, ["Qt", "KDE", "Utility", "TextEditor"]);
        assert_eq!(entry.keywords, ["tekst", "edytor"]);
        assert!(entry.takes_files());
        assert!(entry.shown_in(&["KDE".to_string()]));
        assert!(!entry.shown_in(&["gnome".to_string()]));
        assert!(parse("x.desktop", "/x", "[Desktop Entry]\nType=Link\nURL=https://a\n", &languages).is_none());
        let english = parse("org.kde.kate.desktop", "/x", KATE, &[]).unwrap();
        assert_eq!((english.name.as_str(), english.generic_name.as_str()), ("Kate", "Text Editor"));
    }

    #[test]
    fn only_show_in() {
        let entry = parse("a.desktop", "/x", "[Desktop Entry]\nType=Application\nOnlyShowIn=KDE;LXQt;\n", &[]).unwrap();
        assert!(entry.shown_in(&["X-Maia".to_string(), "KDE".to_string()]));
        assert!(!entry.shown_in(&["GNOME".to_string()]));
        assert!(!entry.shown_in(&[]));
    }
}
