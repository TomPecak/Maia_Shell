//! The user's favourite applications: desktop entry ids in the user's order, one list for every
//! shell, in the service's own file of the Maia version's settings:
//! `$MAIA_CONFIG_DIR/maia-apps-service.json` (`~/.config/maia/<version>/`), `{"favorites": […]}`.
//!
//! An id of an application that is not installed (any more) stays: it is a favourite again when
//! the application comes back. The shells show only the installed ones.
//!
//! Before this service the shells kept their favourites themselves, as Exec= lines in maia.conf
//! (QSettings, `FavoriteAppsList`). The first time there is no file of the service, they are taken
//! over from there, as desktop entry ids.

use std::path::{Path, PathBuf};

use crate::index::Index;
use crate::launch::split_exec;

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

/// A QSettings string list as an ini file has it: "a, b c, \"d, e\"" -> ["a", "b c", "d, e"]
pub fn qsettings_list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut item = String::new();
    let mut quoted = false;
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' => {
                if let Some(next) = chars.next() {
                    item.push(next);
                }
            }
            ',' if !quoted => items.push(std::mem::take(&mut item)),
            _ => item.push(c),
        }
    }
    items.push(item);
    items.into_iter().map(|i| i.trim().to_string()).filter(|i| !i.is_empty()).collect()
}

/// The program of an Exec= line, without its directory ("/opt/x/bin/maia-files-app %U" -> "maia-files-app")
fn program(exec: &str) -> Option<String> {
    let words = split_exec(exec);
    let first = words.first()?;
    Some(first.rsplit('/').next().unwrap_or(first).to_string())
}

/// The application of an Exec= line: the one with this very line, else the one that runs the
/// same program (the line had another path, or no %U)
pub fn id_for_exec(index: &Index, exec: &str) -> Option<String> {
    if let Some(app) = index.apps.iter().find(|a| a.exec == exec) {
        return Some(app.id.clone());
    }
    let wanted = program(exec)?;
    let same = |a: &&crate::desktop::DesktopEntry| program(&a.exec).as_deref() == Some(wanted.as_str());
    // One for menus first (an entry of the same program may be a hidden helper)
    index.apps.iter().filter(same).find(|a| !a.no_display).or_else(|| index.apps.iter().find(same)).map(|a| a.id.clone())
}

/// The favourites the shells kept in maia.conf before (Exec= lines), as desktop entry ids, in
/// their order, each once; lines of no installed application are left out
pub fn from_maia_conf(maia_conf: &Path, index: &Index) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(maia_conf) else { return Vec::new() };
    let mut general = true;
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            general = line == "[General]";
            continue;
        }
        let Some(value) = line.strip_prefix("FavoriteAppsList=") else { continue };
        if !general {
            continue;
        }
        for exec in qsettings_list(value) {
            if let Some(id) = id_for_exec(index, &exec) {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}

/// The favourites at the start: the saved ones, else the ones taken over from maia.conf (then
/// saved, so that it happens once). A file that cannot be read gives none and is left as it is.
pub fn at_start(settings: &Path, index: &Index) -> Vec<String> {
    let path = file(settings);
    match load(&path) {
        Ok(Some(list)) => list,
        Ok(None) => {
            let list = from_maia_conf(&settings.join("maia.conf"), index);
            if !list.is_empty() {
                match save(&path, &list) {
                    Ok(()) => eprintln!("maia-apps-service: {} favourites taken over from maia.conf", list.len()),
                    Err(error) => eprintln!("maia-apps-service: favourites not saved: {error}"),
                }
            }
            list
        }
        Err(error) => {
            eprintln!("maia-apps-service: favourites not read: {error}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::DesktopEntry;

    fn app(id: &str, exec: &str, no_display: bool) -> DesktopEntry {
        DesktopEntry { id: id.into(), name: id.into(), exec: exec.into(), no_display, ..Default::default() }
    }

    fn index() -> Index {
        Index::from_apps(vec![
            app("org.kde.dolphin.desktop", "dolphin %u", false),
            app("org.kde.konsole.desktop", "konsole", false),
            app("org.maia.files.desktop", "/opt/Maia/Maia_0.2.0/bin/maia-files-app %U", false),
            app("org.maia.settings.desktop", "/opt/Maia/Maia_0.2.0/bin/maia-settings", false),
            app("settings-helper.desktop", "/usr/lib/maia-settings --helper", true),
        ])
    }

    #[test]
    fn a_qsettings_list() {
        assert_eq!(qsettings_list("dolphin %u, claude-desktop %U, konsole"), ["dolphin %u", "claude-desktop %U", "konsole"]);
        assert_eq!(qsettings_list(r#""a, b", c \"d\""#), ["a, b", "c \"d\""]);
        assert!(qsettings_list(" ").is_empty());
    }

    #[test]
    fn exec_lines_become_ids() {
        let index = index();
        assert_eq!(id_for_exec(&index, "dolphin %u").as_deref(), Some("org.kde.dolphin.desktop"));
        // Another directory of the same program; the entry for menus, not the helper
        assert_eq!(id_for_exec(&index, "/home/a/deploy/bin/maia-files-app %U").as_deref(), Some("org.maia.files.desktop"));
        assert_eq!(id_for_exec(&index, "maia-settings").as_deref(), Some("org.maia.settings.desktop"));
        assert_eq!(id_for_exec(&index, "claude-desktop %U"), None);
    }

    #[test]
    fn taken_over_from_maia_conf() {
        let dir = std::env::temp_dir().join(format!("maia-apps-favorites-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("maia.conf"),
            "[General]\nFavoriteAppsList=dolphin %u, claude-desktop %U, konsole, /x/maia-settings, maia-settings\n\n[MaiaDock]\nedge=bottom\n",
        )
        .unwrap();
        let index = index();
        let expected = ["org.kde.dolphin.desktop", "org.kde.konsole.desktop", "org.maia.settings.desktop"];
        assert_eq!(at_start(&dir, &index), expected);
        // Saved: the next start reads the service's file, maia.conf no more
        std::fs::write(dir.join("maia.conf"), "[General]\nFavoriteAppsList=konsole\n").unwrap();
        assert_eq!(at_start(&dir, &index), expected);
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
