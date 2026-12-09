//! Pinned applications: named lists of desktop entry ids, each in the user's order, that shells
//! show on their taskbars, docks and start menus. One file of the Maia version's settings:
//! `$MAIA_CONFIG_DIR/maia-apps-pins.json` (`~/.config/maia/<version>/`),
//! `{"lists": {"global/dock": […], "org.maia.lumen/taskbar": […]}}`.
//!
//! A list is named by its scope and a panel name (`key`): "global/<panel>" for every frontend,
//! "<frontend>/<panel>" for one. As with the favourites, an id of an application that is not
//! installed (any more) stays; the shells show only the installed ones.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use crate::favorites::{insert, remove};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Frontend,
}

/// A name of a frontend or a panel: letters, digits, ".", "_" and "-" (never "/": the key's separator)
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The key of a list: "global/<panel>" or "<frontend>/<panel>"
pub fn key(scope: Scope, frontend: &str, panel: &str) -> Result<String, String> {
    if !valid_name(panel) {
        return Err(format!("“{panel}” is not a panel name (letters, digits, “.”, “_”, “-”)"));
    }
    match scope {
        Scope::Global => Ok(format!("global/{panel}")),
        Scope::Frontend if !valid_name(frontend) || frontend == "global" => {
            Err(format!("“{frontend}” is not a frontend id (“org.maia.lumen”)"))
        }
        Scope::Frontend => Ok(format!("{frontend}/{panel}")),
    }
}

pub fn file(settings: &Path) -> PathBuf {
    settings.join("maia-apps-pins.json")
}

pub type Lists = BTreeMap<String, Vec<String>>;

/// The saved lists; none without a file
pub fn load(path: &Path) -> Result<Lists, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Lists::new()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut lists = Lists::new();
    if let Some(saved) = value.get("lists").and_then(|l| l.as_object()) {
        for (key, items) in saved {
            let Some(items) = items.as_array() else { continue };
            let ids = items.iter().filter_map(|i| i.as_str()).filter(|i| !i.is_empty()).map(str::to_string).collect();
            lists.insert(key.clone(), ids);
        }
    }
    Ok(lists)
}

/// Written whole, through a temporary file (never half the lists after a crash)
pub fn save(path: &Path, lists: &Lists) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&serde_json::json!({ "lists": lists })).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.new");
    std::fs::write(&temporary, text + "\n").map_err(|e| format!("{}: {e}", temporary.display()))?;
    std::fs::rename(&temporary, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The lists at the start: the saved ones. A file that cannot be read gives none and is left as
/// it is until the next change writes it anew.
pub fn at_start(settings: &Path) -> Lists {
    match load(&file(settings)) {
        Ok(lists) => lists,
        Err(error) => {
            eprintln!("maia-apps-service: pinned applications not read: {error}");
            Lists::new()
        }
    }
}

/// A list's first content: from each group of alternatives the first installed one, each once
pub fn from_defaults(defaults: &[Vec<String>], installed: impl Fn(&str) -> bool) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for group in defaults {
        if let Some(app) = group.iter().find(|app| installed(app)) {
            if !list.contains(app) {
                list.push(app.clone());
            }
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(key(Scope::Global, "", "dock").unwrap(), "global/dock");
        assert_eq!(key(Scope::Global, "org.maia.lumen", "dock").unwrap(), "global/dock");
        assert_eq!(key(Scope::Frontend, "org.maia.lumen", "taskbar").unwrap(), "org.maia.lumen/taskbar");
        assert!(key(Scope::Frontend, "", "taskbar").is_err());
        // A frontend cannot reach the global lists, nor another key through "/"
        assert!(key(Scope::Frontend, "global", "dock").is_err());
        assert!(key(Scope::Frontend, "org.maia.lumen/x", "taskbar").is_err());
        assert!(key(Scope::Global, "", "a/b").is_err());
        assert!(key(Scope::Global, "", "").is_err());
        assert!(key(Scope::Global, "", "start menu").is_err());
    }

    #[test]
    fn defaults_take_the_first_installed() {
        let group = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let defaults = vec![
            group(&["firefox.desktop", "firefox_firefox.desktop"]),
            group(&["missing.desktop"]),
            group(&["org.kde.kate.desktop"]),
            group(&["firefox_firefox.desktop"]),
        ];
        let installed = |app: &str| app != "firefox.desktop" && app != "missing.desktop";
        assert_eq!(from_defaults(&defaults, installed), ["firefox_firefox.desktop", "org.kde.kate.desktop"]);
    }

    #[test]
    fn saved_and_read() {
        let dir = std::env::temp_dir().join(format!("maia-apps-pins-{}", std::process::id()));
        let path = file(&dir);
        assert!(at_start(&dir).is_empty());
        let mut lists = Lists::new();
        lists.insert("global/dock".into(), vec!["firefox.desktop".into()]);
        lists.insert("org.maia.lumen/taskbar".into(), vec![]);
        save(&path, &lists).unwrap();
        assert_eq!(load(&path).unwrap(), lists);
        std::fs::write(&path, "not json").unwrap();
        assert!(load(&path).is_err());
        assert!(at_start(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
