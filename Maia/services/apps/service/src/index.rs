//! The applications of the session: every desktop entry of the data directories' applications/
//! (the first directory winning for an id, also when its entry is hidden), the ones the session
//! shows (OnlyShowIn/NotShowIn, TryExec installed), with what they open (MimeType=, mimeapps.list).
//! Read whole on a blocking thread; read again when the directories change (see watch.rs).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use maia_mime::MimeDb;

use crate::desktop::{self, DesktopEntry};
use crate::launch::find_program;
use crate::mimeapps::{self, MimeApps};

/// Where the index comes from, as the session sets it
#[derive(Clone, Debug)]
pub struct Dirs {
    /// $XDG_DATA_HOME first, then $XDG_DATA_DIRS
    pub data: Vec<PathBuf>,
    pub config_home: PathBuf,
    pub config_dirs: Vec<PathBuf>,
    /// XDG_CURRENT_DESKTOP ("KDE", "X-Maia")
    pub desktops: Vec<String>,
    pub languages: Vec<String>,
}

impl Dirs {
    pub fn from_env() -> Dirs {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
        let config_home =
            std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
        let config_dirs = std::env::var("XDG_CONFIG_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/etc/xdg".into());
        Dirs {
            data: maia_mime::data_dirs(),
            config_home,
            config_dirs: config_dirs.split(':').filter(|d| !d.is_empty()).map(PathBuf::from).collect(),
            desktops: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(str::to_string).collect(),
            languages: maia_mime::languages(),
        }
    }

    pub fn mimeapps_files(&self) -> Vec<PathBuf> {
        mimeapps::list_files(&self.config_home, &self.config_dirs, &self.data, &self.desktops)
    }

    /// The user's own list, where setDefault writes
    pub fn user_mimeapps(&self) -> PathBuf {
        self.config_home.join("mimeapps.list")
    }
}

#[derive(Default)]
pub struct Index {
    /// Sorted by name
    pub apps: Vec<DesktopEntry>,
    by_id: HashMap<String, usize>,
    by_mime: HashMap<String, Vec<usize>>,
    mime_apps: MimeApps,
}

/// Every .desktop file below `dir`, with its id ("kde/kate.desktop" → "kde-kate.desktop")
fn desktop_files(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if path.is_dir() {
            desktop_files(&path, &format!("{prefix}{name}-"), out);
        } else if name.ends_with(".desktop") {
            out.push((format!("{prefix}{name}"), path));
        }
    }
}

/// Reads the index. Blocking (a few hundred small files).
pub fn scan(dirs: &Dirs) -> Index {
    let mut seen: HashSet<String> = HashSet::new();
    let mut apps: Vec<DesktopEntry> = Vec::new();
    for data in &dirs.data {
        let mut files = Vec::new();
        desktop_files(&data.join("applications"), "", &mut files);
        for (id, path) in files {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let Some(entry) = desktop::parse(&id, &path.to_string_lossy(), &text, &dirs.languages) else { continue };
            if entry.hidden || !entry.shown_in(&dirs.desktops) || entry.exec.is_empty() {
                continue;
            }
            if !entry.try_exec.is_empty() && find_program(&entry.try_exec).is_none() {
                continue;
            }
            apps.push(entry);
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    let mut index = Index { mime_apps: MimeApps::read(&dirs.mimeapps_files()), ..Index::default() };
    for (i, app) in apps.iter().enumerate() {
        index.by_id.insert(app.id.clone(), i);
        for mime in &app.mime_types {
            index.by_mime.entry(mime.clone()).or_default().push(i);
        }
    }
    index.apps = apps;
    index
}

impl Index {
    /// An index of these entries (tests; no associations)
    pub fn from_apps(apps: Vec<DesktopEntry>) -> Index {
        let mut index = Index::default();
        for (i, app) in apps.iter().enumerate() {
            index.by_id.insert(app.id.clone(), i);
            for mime in &app.mime_types {
                index.by_mime.entry(mime.clone()).or_default().push(i);
            }
        }
        index.apps = apps;
        index
    }

    pub fn get(&self, id: &str) -> Option<&DesktopEntry> {
        self.by_id.get(id).map(|&i| &self.apps[i])
    }

    /// What opens a type: its default and every application that can, the default first, then the
    /// associations of the type and of its parents (the nearest first). The default is the first
    /// installed one named for the type or a parent; else the first association that is not only
    /// one of application/octet-stream (any file).
    pub fn apps_for<'a>(&'a self, mime: &MimeDb, mime_type: &str) -> (Option<&'a DesktopEntry>, Vec<&'a DesktopEntry>) {
        let types =
            if mime_type.starts_with("x-scheme-handler/") { vec![mime_type.to_string()] } else { mime.ancestors(mime_type) };
        let mut default = None;
        'defaults: for t in &types {
            for id in self.mime_apps.defaults(t) {
                if let Some(app) = self.get(id).filter(|_| !self.mime_apps.removed(t, id)) {
                    default = Some(app);
                    break 'defaults;
                }
            }
        }
        let mut list: Vec<&DesktopEntry> = Vec::new();
        let mut fallback = None;
        for t in &types {
            let associated = self.mime_apps.added(t).filter_map(|id| self.get(id)).chain(
                self.by_mime.get(t.as_str()).into_iter().flatten().map(|&i| &self.apps[i]),
            );
            for app in associated {
                if self.mime_apps.removed(t, &app.id) || list.iter().any(|a| a.id == app.id) {
                    continue;
                }
                if fallback.is_none() && t != "application/octet-stream" {
                    fallback = Some(app);
                }
                list.push(app);
            }
        }
        let default = default.or(fallback);
        if let Some(default) = default {
            list.retain(|a| a.id != default.id);
            list.insert(0, default);
        }
        (default, list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn app(name: &str, mime: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec=sh -c true %F\nMimeType={mime}\n")
    }

    #[test]
    fn what_opens_what() {
        let root = std::env::temp_dir().join(format!("maia-apps-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let user = root.join("user");
        let system = root.join("system");
        write(&system.join("applications/kate.desktop"), &app("Kate", "text/plain;"));
        write(&system.join("applications/vendor/viewer.desktop"), &app("Viewer", "image/png;"));
        write(&system.join("applications/hex.desktop"), &app("Hex", "application/octet-stream;"));
        write(&system.join("applications/csrc.desktop"), &app("C IDE", "text/x-csrc;"));
        write(&system.join("applications/gone.desktop"), &app("Gone", "text/plain;"));
        write(&system.join("applications/gnome-only.desktop"), &(app("Gnome", "text/plain;") + "OnlyShowIn=GNOME;\n"));
        write(&system.join("applications/missing.desktop"), &(app("Missing", "text/plain;") + "TryExec=no-such-program\n"));
        // The user's entry of the same id hides the system's
        write(&user.join("applications/gone.desktop"), "[Desktop Entry]\nType=Application\nName=Gone\nExec=x\nHidden=true\n");
        write(&root.join("config/mimeapps.list"), "[Default Applications]\nimage/png=missing-app.desktop;vendor-viewer.desktop;\n");
        let dirs = Dirs {
            data: vec![user, system],
            config_home: root.join("config"),
            config_dirs: vec![],
            desktops: vec!["KDE".into()],
            languages: vec![],
        };
        let index = scan(&dirs);
        let names: Vec<&str> = index.apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["C IDE", "Hex", "Kate", "Viewer"]);
        assert!(index.get("vendor-viewer.desktop").is_some());

        let mime = MimeDb::load(&[PathBuf::from("/usr/share")], vec![]);
        let (default, apps) = index.apps_for(&mime, "image/png");
        assert_eq!(default.map(|a| a.id.as_str()), Some("vendor-viewer.desktop"));
        assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Viewer", "Hex"]);
        // A C source: its own application, then text editors, then any file's
        let (default, apps) = index.apps_for(&mime, "text/x-csrc");
        assert_eq!(default.map(|a| a.name.as_str()), Some("C IDE"));
        assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["C IDE", "Kate", "Hex"]);
        // Only "any file" applications: no default
        let (default, apps) = index.apps_for(&mime, "application/x-unknown-thing");
        assert!(default.is_none());
        assert_eq!(apps.len(), 1);
        let (default, apps) = index.apps_for(&mime, "x-scheme-handler/https");
        assert!(default.is_none() && apps.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
