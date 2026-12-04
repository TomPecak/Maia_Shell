//! Desktop entries (.desktop files) as the Desktop Entry Specification has them, for Maia's
//! services: the group [Desktop Entry] of an application, its localized keys (Name[pl_PL],
//! Name[pl], Name), its escapes (\s \n \t \r \\) and lists ("a;b;", "\;" inside a value), the
//! words of Exec= (its quoting rules) and the command of an entry started without files.
//!
//! Used by maia-apps-service (the applications, starting them with files) and
//! maia-session-service (the autostart entries).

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
    /// The keys of other desktops and programs (X-GNOME-Autostart-enabled, X-KDE-…), unlocalized
    pub extra: std::collections::BTreeMap<String, String>,
}

impl DesktopEntry {
    /// Exec= has a place for files or URLs
    pub fn takes_files(&self) -> bool {
        split_exec(&self.exec).iter().any(|w| matches!(w.as_str(), "%f" | "%F" | "%u" | "%U"))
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

/// Splits Exec= into words (quoting rules of the specification)
pub fn split_exec(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_word = true;
                while let Some(q) = chars.next() {
                    match q {
                        '"' => break,
                        '\\' => {
                            if let Some(escaped) = chars.next() {
                                word.push(escaped);
                            }
                        }
                        other => word.push(other),
                    }
                }
            }
            ' ' | '\t' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            other => {
                in_word = true;
                word.push(other);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    words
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
        extra: values
            .iter()
            .filter(|(key, (rank, _))| key.starts_with("X-") && *rank == usize::MAX)
            .map(|(key, (_, value))| (key.to_string(), unescape(value)))
            .collect(),
    })
}

/// The command of an entry started without files or URLs: Exec= in words, its field codes for
/// files left out, %i as --icon <Icon=>, %c as Name=, %k as the file, %% as %
pub fn command_without_files(entry: &DesktopEntry) -> Vec<String> {
    let mut command = Vec::new();
    for word in split_exec(&entry.exec) {
        match word.as_str() {
            "%f" | "%F" | "%u" | "%U" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
            "%i" => {
                if !entry.icon.is_empty() {
                    command.push("--icon".to_string());
                    command.push(entry.icon.clone());
                }
            }
            "%c" => command.push(entry.name.clone()),
            "%k" => command.push(entry.file.clone()),
            _ => command.push(word.replace("%%", "%")),
        }
    }
    command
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
    fn other_keys_and_the_command() {
        let text = "[Desktop Entry]\nType=Application\nName=Sync\nIcon=sync\nExec=\"/opt/My Sync/sync\" --icon-from %i %U --name %c\n\
                    X-GNOME-Autostart-enabled=false\nX-GNOME-Autostart-Delay=5\nX-KDE-Thing[pl]=x\n";
        let entry = parse("sync.desktop", "/etc/xdg/autostart/sync.desktop", text, &["pl".to_string()]).unwrap();
        assert_eq!(entry.extra.get("X-GNOME-Autostart-enabled").map(String::as_str), Some("false"));
        assert_eq!(entry.extra.get("X-GNOME-Autostart-Delay").map(String::as_str), Some("5"));
        // Localized keys of others are not kept
        assert!(!entry.extra.contains_key("X-KDE-Thing"));
        assert_eq!(command_without_files(&entry), ["/opt/My Sync/sync", "--icon-from", "--icon", "sync", "--name", "Sync"]);
    }

    #[test]
    fn exec_words() {
        assert_eq!(split_exec(r#"kate -b %U"#), ["kate", "-b", "%U"]);
        assert_eq!(split_exec(r#""/opt/My App/run" --name "a \"b\"""#), ["/opt/My App/run", "--name", r#"a "b""#]);
        assert!(split_exec("   ").is_empty());
    }

    #[test]
    fn only_show_in() {
        let entry = parse("a.desktop", "/x", "[Desktop Entry]\nType=Application\nOnlyShowIn=KDE;LXQt;\n", &[]).unwrap();
        assert!(entry.shown_in(&["X-Maia".to_string(), "KDE".to_string()]));
        assert!(!entry.shown_in(&["GNOME".to_string()]));
        assert!(!entry.shown_in(&[]));
    }
}
