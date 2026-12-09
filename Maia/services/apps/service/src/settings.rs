//! The service's own settings: one file for the process, every setting it keeps in it, in the
//! settings of the Maia version: `$MAIA_CONFIG_DIR/maia-apps-service.json`
//! (`~/.config/maia/<version>/`):
//!
//! ```json
//! { "favorites": ["org.kde.kate.desktop", …],
//!   "pins": { "global/dock": […], "org.maia.lumen/taskbar": […] } }
//! ```
//!
//! The favourites (favorites.rs) and the lists of pinned applications (pins.rs). The file is read
//! at the start and written whole after every change, through a temporary file: a change of one
//! setting never loses another, and a crash never leaves half a file.

use std::path::{Path, PathBuf};

use crate::pins::Lists;

/// The Maia version the service belongs to (set by the CMake build; "dev" for a plain cargo build)
pub const MAIA_VERSION: &str = match option_env!("MAIA_VERSION") {
    Some(version) => version,
    None => "dev",
};

/// The settings of this Maia version: $MAIA_CONFIG_DIR (the session sets it), else
/// $XDG_CONFIG_HOME/maia/<version>
pub fn settings_dir(config_home: &Path) -> PathBuf {
    match std::env::var_os("MAIA_CONFIG_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => config_home.join("maia").join(MAIA_VERSION),
    }
}

/// The file of this process
pub fn file(settings: &Path) -> PathBuf {
    settings.join("maia-apps-service.json")
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// Desktop entry ids, in the user's order
    pub favorites: Vec<String>,
    /// The lists of pinned applications by their keys ("global/dock")
    pub pins: Lists,
}

fn ids(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(|v| v.as_array())
        .map(|items| items.iter().filter_map(|i| i.as_str()).filter(|i| !i.is_empty()).map(str::to_string).collect())
        .unwrap_or_default()
}

/// The saved settings; the defaults without a file
pub fn load(path: &Path) -> Result<Settings, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut settings = Settings { favorites: ids(value.get("favorites")), pins: Lists::new() };
    if let Some(lists) = value.get("pins").and_then(|l| l.as_object()) {
        for (key, list) in lists {
            settings.pins.insert(key.clone(), ids(Some(list)));
        }
    }
    Ok(settings)
}

/// Written whole, through a temporary file
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let value = serde_json::json!({ "favorites": settings.favorites, "pins": settings.pins });
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.new");
    std::fs::write(&temporary, text + "\n").map_err(|e| format!("{}: {e}", temporary.display()))?;
    std::fs::rename(&temporary, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The settings at the start: the saved ones. A file that cannot be read gives the defaults and is
/// left as it is until the next change writes it anew.
pub fn at_start(settings: &Path) -> Settings {
    match load(&file(settings)) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("maia-apps-service: settings not read: {error}");
            Settings::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_without_a_file() {
        let dir = std::env::temp_dir().join(format!("maia-apps-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(at_start(&dir), Settings::default());
        assert!(!file(&dir).exists());
        std::fs::write(file(&dir), "not json").unwrap();
        assert_eq!(at_start(&dir), Settings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn everything_in_one_file() {
        let path = std::env::temp_dir().join(format!("maia-apps-settings-{}.json", std::process::id()));
        let mut settings = Settings { favorites: vec!["org.kde.kate.desktop".into()], pins: Lists::new() };
        settings.pins.insert("global/dock".into(), vec!["firefox.desktop".into()]);
        settings.pins.insert("org.maia.lumen/taskbar".into(), vec![]);
        save(&path, &settings).unwrap();
        assert_eq!(load(&path).unwrap(), settings);
        // A file with only the favourites (as before the pinned applications) reads too
        std::fs::write(&path, r#"{"favorites": ["a.desktop"]}"#).unwrap();
        assert_eq!(load(&path).unwrap(), Settings { favorites: vec!["a.desktop".into()], pins: Lists::new() });
        std::fs::write(&path, "not json").unwrap();
        assert!(load(&path).is_err());
        std::fs::remove_file(&path).unwrap();
    }
}
