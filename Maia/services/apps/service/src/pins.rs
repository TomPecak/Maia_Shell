//! Pinned applications: named lists of desktop entry ids, each in the user's order, that shells
//! show on their taskbars, docks and start menus, kept in the service's own settings (settings.rs:
//! `"pins"` of `maia-apps-service.json`).
//!
//! A list is named by its scope and a panel name (`ListName`): a panel of every frontend
//! (scope Global) or of one frontend. As with the favourites, an id of an application that is not
//! installed (any more) stays; the shells show only the installed ones.

use std::collections::BTreeMap;

pub use crate::favorites::{insert, remove};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Global,
    Frontend,
}

/// A name of a frontend or a panel: letters, digits, ".", "_" and "-"
fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The name of a list: a panel of every frontend (frontend None: scope Global) or of one
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ListName {
    pub frontend: Option<String>,
    pub panel: String,
}

impl std::fmt::Display for ListName {
    /// For people (logs): "dock (every frontend)", "taskbar of org.maia.lumen"
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.frontend {
            None => write!(f, "{} (every frontend)", self.panel),
            Some(frontend) => write!(f, "{} of {frontend}", self.panel),
        }
    }
}

/// The name of a list from a request; a frontend's id is ignored for scope Global
pub fn key(scope: Scope, frontend: &str, panel: &str) -> Result<ListName, String> {
    if !valid_name(panel) {
        return Err(format!("“{panel}” is not a panel name (letters, digits, “.”, “_”, “-”)"));
    }
    match scope {
        Scope::Global => Ok(ListName { frontend: None, panel: panel.to_string() }),
        Scope::Frontend if !valid_name(frontend) => Err(format!("“{frontend}” is not a frontend id (“org.maia.lumen”)")),
        Scope::Frontend => Ok(ListName { frontend: Some(frontend.to_string()), panel: panel.to_string() }),
    }
}

pub type Lists = BTreeMap<ListName, Vec<String>>;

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
    fn names() {
        let global = |panel: &str| ListName { frontend: None, panel: panel.into() };
        let of = |frontend: &str, panel: &str| ListName { frontend: Some(frontend.into()), panel: panel.into() };
        assert_eq!(key(Scope::Global, "", "dock").unwrap(), global("dock"));
        assert_eq!(key(Scope::Global, "org.maia.lumen", "dock").unwrap(), global("dock"));
        assert_eq!(key(Scope::Frontend, "org.maia.lumen", "taskbar").unwrap(), of("org.maia.lumen", "taskbar"));
        // A frontend may be called anything, "global" too: its lists are never the global ones
        assert_eq!(key(Scope::Frontend, "global", "dock").unwrap(), of("global", "dock"));
        assert_ne!(key(Scope::Frontend, "global", "dock").unwrap(), global("dock"));
        assert!(key(Scope::Frontend, "", "taskbar").is_err());
        assert!(key(Scope::Frontend, "org.maia.lumen/x", "taskbar").is_err());
        assert!(key(Scope::Global, "", "a/b").is_err());
        assert!(key(Scope::Global, "", "").is_err());
        assert!(key(Scope::Global, "", "start menu").is_err());
        assert_eq!(of("org.maia.lumen", "taskbar").to_string(), "taskbar of org.maia.lumen");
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
