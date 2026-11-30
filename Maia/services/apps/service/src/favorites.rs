//! The user's favourite applications: desktop entry ids in the user's order, one list for every
//! shell, in the service's own file of the Maia version's settings:
//! `$MAIA_CONFIG_DIR/maia-apps-service.json` (`~/.config/maia/<version>/`), `{"favorites": […]}`.
//!
//! An id of an application that is not installed (any more) stays: it is a favourite again when
//! the application comes back. The shells show only the installed ones.

use std::path::{Path, PathBuf};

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

pub fn file(settings: &Path) -> PathBuf {
    settings.join("maia-apps-service.json")
}

/// The saved list; None when there is no file yet
pub fn load(path: &Path) -> Result<Option<Vec<String>>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let list = value.get("favorites").and_then(|f| f.as_array()).map(|items| {
        items.iter().filter_map(|i| i.as_str()).filter(|i| !i.is_empty()).map(str::to_string).collect()
    });
    Ok(Some(list.unwrap_or_default()))
}

/// Written whole, through a temporary file (never half a list after a crash)
pub fn save(path: &Path, favorites: &[String]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(&serde_json::json!({ "favorites": favorites })).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.new");
    std::fs::write(&temporary, text + "\n").map_err(|e| format!("{}: {e}", temporary.display()))?;
    std::fs::rename(&temporary, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// `app` before `before` ("" or not in the list: at the end); already there: moved
pub fn insert(list: &[String], app: &str, before: &str) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter(|a| *a != app).cloned().collect();
    let at = out.iter().position(|a| a == before).unwrap_or(out.len());
    out.insert(at, app.to_string());
    out
}

pub fn remove(list: &[String], app: &str) -> Vec<String> {
    list.iter().filter(|a| *a != app).cloned().collect()
}

/// The favourites at the start: the saved ones; none without a file. A file that cannot be read
/// gives none and is left as it is (the next change writes it anew).
pub fn at_start(settings: &Path) -> Vec<String> {
    match load(&file(settings)) {
        Ok(list) => list.unwrap_or_default(),
        Err(error) => {
            eprintln!("maia-apps-service: favourites not read: {error}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_without_a_file() {
        let dir = std::env::temp_dir().join(format!("maia-apps-favorites-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(at_start(&dir).is_empty());
        assert!(!file(&dir).exists());
        std::fs::write(file(&dir), "not json").unwrap();
        assert!(at_start(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn adding_moving_removing() {
        let list: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert_eq!(insert(&list, "d", ""), ["a", "b", "c", "d"]);
        assert_eq!(insert(&list, "d", "b"), ["a", "d", "b", "c"]);
        // Already one: moved
        assert_eq!(insert(&list, "c", "a"), ["c", "a", "b"]);
        assert_eq!(insert(&list, "a", "none"), ["b", "c", "a"]);
        assert_eq!(remove(&list, "b"), ["a", "c"]);
    }

    #[test]
    fn saved_and_read() {
        let path = std::env::temp_dir().join(format!("maia-apps-favorites-{}.json", std::process::id()));
        let list: Vec<String> = ["org.kde.kate.desktop", "firefox.desktop"].map(String::from).to_vec();
        save(&path, &list).unwrap();
        assert_eq!(load(&path).unwrap(), Some(list));
        std::fs::write(&path, "not json").unwrap();
        assert!(load(&path).is_err());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(load(&path).unwrap(), None);
    }
}
