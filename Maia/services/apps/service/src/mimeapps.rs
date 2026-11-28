//! Default applications and associations, as the "Association between MIME types and
//! applications" specification has them: mimeapps.list files, the most important first
//! ($XDG_CONFIG_HOME, $XDG_CONFIG_DIRS, then the data directories' applications/; in each the
//! <desktop>-mimeapps.list of the session's desktops before mimeapps.list), each with
//! [Default Applications], [Added Associations] and [Removed Associations].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Default, Debug)]
struct ListFile {
    defaults: HashMap<String, Vec<String>>,
    added: HashMap<String, Vec<String>>,
    removed: HashMap<String, Vec<String>>,
}

#[derive(Default, Debug)]
pub struct MimeApps {
    files: Vec<ListFile>,
}

/// The mimeapps.list files to read, the most important first
pub fn list_files(config_home: &Path, config_dirs: &[PathBuf], data_dirs: &[PathBuf], desktops: &[String]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec![config_home.to_path_buf()];
    dirs.extend(config_dirs.iter().cloned());
    dirs.extend(data_dirs.iter().map(|d| d.join("applications")));
    let mut files = Vec::new();
    for dir in dirs {
        for desktop in desktops {
            files.push(dir.join(format!("{}-mimeapps.list", desktop.to_lowercase())));
        }
        files.push(dir.join("mimeapps.list"));
    }
    files
}

fn values(value: &str) -> Vec<String> {
    value.split(';').map(str::trim).filter(|v| !v.is_empty()).map(str::to_string).collect()
}

fn parse(text: &str) -> ListFile {
    let mut file = ListFile::default();
    let mut group = "";
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            group = line;
            continue;
        }
        let Some((mime, apps)) = line.split_once('=') else { continue };
        let target = match group {
            "[Default Applications]" => &mut file.defaults,
            "[Added Associations]" => &mut file.added,
            "[Removed Associations]" => &mut file.removed,
            _ => continue,
        };
        target.entry(mime.trim().to_string()).or_default().extend(values(apps));
    }
    file
}

impl MimeApps {
    /// Reads the files that exist. Blocking.
    pub fn read(paths: &[PathBuf]) -> MimeApps {
        MimeApps { files: paths.iter().filter_map(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).collect() }
    }

    /// The defaults named for a type, the most important first
    pub fn defaults<'a>(&'a self, mime: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.files.iter().filter_map(move |f| f.defaults.get(mime)).flatten().map(String::as_str)
    }

    /// The added associations of a type, the most important first
    pub fn added<'a>(&'a self, mime: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.files.iter().filter_map(move |f| f.added.get(mime)).flatten().map(String::as_str)
    }

    /// An association removed by the user or the system
    pub fn removed(&self, mime: &str, app: &str) -> bool {
        self.files.iter().any(|f| f.removed.get(mime).is_some_and(|apps| apps.iter().any(|a| a == app)))
    }
}

type Groups = Vec<(String, Vec<String>)>;

/// The index of a group, added at the end when it is not there
fn group(groups: &mut Groups, name: &str) -> usize {
    match groups.iter().position(|(g, _)| g == name) {
        Some(i) => i,
        None => {
            groups.push((name.to_string(), Vec::new()));
            groups.len() - 1
        }
    }
}

/// The user's default for a type in `path` (their mimeapps.list), the other lines as they were;
/// the application also first among the added associations. `app` "" removes the default.
/// Written to a new file that replaces the old one. Blocking.
pub fn set_default(path: &Path, mime: &str, app: &str) -> std::io::Result<()> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut groups: Groups = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with('[') {
            groups.push((line.trim().to_string(), Vec::new()));
        } else if let Some((_, lines)) = groups.last_mut() {
            lines.push(line.to_string());
        } else {
            groups.push((String::new(), vec![line.to_string()]));
        }
    }
    let key_of = |line: &str| line.split_once('=').map(|(k, _)| k.trim().to_string());

    let defaults = group(&mut groups, "[Default Applications]");
    let lines = &mut groups[defaults].1;
    lines.retain(|l| key_of(l).as_deref() != Some(mime));
    if !app.is_empty() {
        let at = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
        lines.insert(at, format!("{mime}={app};"));
        let added = group(&mut groups, "[Added Associations]");
        let lines = &mut groups[added].1;
        let mut apps = vec![app.to_string()];
        if let Some(i) = lines.iter().position(|l| key_of(l).as_deref() == Some(mime)) {
            let old = lines.remove(i);
            apps.extend(values(old.split_once('=').map_or("", |(_, v)| v)).into_iter().filter(|a| a != app));
            lines.insert(i, format!("{mime}={};", apps.join(";")));
        } else {
            let at = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
            lines.insert(at, format!("{mime}={app};"));
        }
    }

    let mut out = String::new();
    for (i, (name, lines)) in groups.iter().enumerate() {
        if !name.is_empty() {
            // A blank line between groups, not after the comments at the top
            if i > 0 && !groups[i - 1].0.is_empty() {
                out.push('\n');
            }
            out.push_str(name);
            out.push('\n');
        }
        let mut lines: Vec<&String> = lines.iter().collect();
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        for line in lines {
            out.push_str(line);
            out.push('\n');
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension(format!("list.new-{}", std::process::id()));
    std::fs::write(&temporary, out)?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_in_their_order() {
        let files = list_files(Path::new("/c"), &[PathBuf::from("/etc/xdg")], &[PathBuf::from("/d")], &["KDE".to_string()]);
        let files: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
        assert_eq!(files, ["/c/kde-mimeapps.list", "/c/mimeapps.list", "/etc/xdg/kde-mimeapps.list", "/etc/xdg/mimeapps.list",
                           "/d/applications/kde-mimeapps.list", "/d/applications/mimeapps.list"]);
    }

    #[test]
    fn reading_and_writing() {
        let dir = std::env::temp_dir().join(format!("maia-apps-mimeapps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let user = dir.join("mimeapps.list");
        let system = dir.join("system.list");
        std::fs::write(&user, "# mine\n[Default Applications]\ntext/html=chrome.desktop\n\n[Removed Associations]\ntext/plain=vim.desktop;\n").unwrap();
        std::fs::write(&system, "[Default Applications]\ntext/plain=gedit.desktop;kate.desktop\n[Added Associations]\ntext/plain=vim.desktop;nano.desktop;\n").unwrap();
        let apps = MimeApps::read(&[user.clone(), dir.join("missing.list"), system.clone()]);
        assert_eq!(apps.defaults("text/plain").collect::<Vec<_>>(), ["gedit.desktop", "kate.desktop"]);
        assert_eq!(apps.added("text/plain").collect::<Vec<_>>(), ["vim.desktop", "nano.desktop"]);
        assert!(apps.removed("text/plain", "vim.desktop"));

        set_default(&user, "text/plain", "kate.desktop").unwrap();
        set_default(&user, "text/html", "firefox.desktop").unwrap();
        let text = std::fs::read_to_string(&user).unwrap();
        assert_eq!(
            text,
            "# mine\n[Default Applications]\ntext/plain=kate.desktop;\ntext/html=firefox.desktop;\n\n\
             [Removed Associations]\ntext/plain=vim.desktop;\n\n\
             [Added Associations]\ntext/plain=kate.desktop;\ntext/html=firefox.desktop;\n"
        );
        let apps = MimeApps::read(&[user.clone(), system]);
        assert_eq!(apps.defaults("text/plain").next(), Some("kate.desktop"));
        set_default(&user, "text/plain", "").unwrap();
        // No default of the user's any more; the association stays
        let apps = MimeApps::read(std::slice::from_ref(&user));
        assert_eq!(apps.defaults("text/plain").next(), None);
        assert_eq!(apps.added("text/plain").next(), Some("kate.desktop"));
        set_default(&dir.join("new/mimeapps.list"), "image/png", "gwenview.desktop").unwrap();
        assert!(std::fs::read_to_string(dir.join("new/mimeapps.list")).unwrap().starts_with("[Default Applications]\nimage/png=gwenview.desktop;\n"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
