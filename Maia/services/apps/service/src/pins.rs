//! Pinned applications: named lists of desktop entry ids, each in the user's order, that shells
//! show on their taskbars, docks and start menus, kept in the service's own settings (settings.rs:
//! `"pins"` of `maia-apps-service.json`, `{"global/dock": […], "org.maia.lumen/taskbar": […]}`).
//!
//! A list is named by its scope and a panel name (`key`): "global/<panel>" for every frontend,
//! "<frontend>/<panel>" for one. As with the favourites, an id of an application that is not
//! installed (any more) stays; the shells show only the installed ones.

use std::collections::BTreeMap;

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

pub type Lists = BTreeMap<String, Vec<String>>;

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
}
