//! The frontends of Maia Shell: the ones installed (their metadata.json), the one the user chose
//! (maia-session-service.json) and the one a session starts with.
//!
//! A frontend is a directory with a metadata.json in KDE's KPlugin format:
//!
//! ```json
//! { "KPlugin": { "Id": "org.maia.lumen", "Name": "Lumen", "Name[pl]": "Lumen",
//!                "Description": "…", "Icon": "…", "Version": "0.2.0", "FormFactors": ["desktop"] },
//!   "X-Maia-Entry": "shell/Main.qml", "X-Maia-Preview": "assets/preview.png" }
//! ```
//!
//! The directories of session.toml ([frontends] directories) are read in their order: a frontend
//! of an earlier one hides one of the same id in a later one. A directory without a metadata.json,
//! or with a broken one, is not a frontend (said in the log).
//!
//! Pure functions and plain files; session.rs runs the shells.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Frontend {
    /// KPlugin.Id: "org.maia.lumen"
    pub id: String,
    /// In the session's language
    pub name: String,
    pub description: String,
    /// An icon name, or an absolute path ("" none)
    pub icon: String,
    /// An absolute path ("" none)
    pub preview: String,
    pub form_factors: Vec<String>,
    pub version: String,
    /// Its directory: the root of its QML module
    pub directory: PathBuf,
    /// The QML file of its shell (X-Maia-Entry, absolute)
    pub entry: PathBuf,
}

/// An id is reverse-DNS: lower-case letters, digits, "-" and "_", in at least two parts
pub fn valid_id(id: &str) -> bool {
    id.len() <= 200
        && id.split('.').count() >= 2
        && id.split('.').all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        })
}

/// A key of KPlugin in the first of the languages it has ("Name[pl_PL]", "Name[pl]"), else as is
fn localized(plugin: &serde_json::Map<String, Value>, key: &str, languages: &[String]) -> String {
    languages
        .iter()
        .find_map(|language| plugin.get(&format!("{key}[{language}]")).and_then(Value::as_str))
        .or_else(|| plugin.get(key).and_then(Value::as_str))
        .unwrap_or_default()
        .to_string()
}

/// A path of the metadata, inside the frontend's directory (no "..", not absolute)
fn inside(directory: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    let plain = path.components().all(|c| matches!(c, std::path::Component::Normal(_)));
    (plain && !relative.is_empty()).then(|| directory.join(path))
}

/// A frontend from its directory's metadata.json
pub fn read(directory: &Path, languages: &[String]) -> Result<Frontend, String> {
    let file = directory.join("metadata.json");
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    parse(&text, directory, languages).map_err(|e| format!("{}: {e}", file.display()))
}

/// A frontend from the text of its metadata.json; its paths are checked on `directory`
pub fn parse(text: &str, directory: &Path, languages: &[String]) -> Result<Frontend, String> {
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let plugin = root.get("KPlugin").and_then(Value::as_object).ok_or("no KPlugin object")?;
    let id = plugin.get("Id").and_then(Value::as_str).ok_or("no KPlugin.Id")?;
    if !valid_id(id) {
        return Err(format!("“{id}” is not an id (reverse-DNS: “org.maia.lumen”)"));
    }
    let name = localized(plugin, "Name", languages);
    if name.is_empty() {
        return Err("no KPlugin.Name".into());
    }
    let entry_name = root.get("X-Maia-Entry").and_then(Value::as_str).ok_or("no X-Maia-Entry")?;
    let entry = inside(directory, entry_name).ok_or_else(|| format!("X-Maia-Entry “{entry_name}” is not a path inside the frontend"))?;
    if !entry.is_file() {
        return Err(format!("X-Maia-Entry {} does not exist", entry.display()));
    }
    // A file of the frontend, else an icon name of the theme ("org.kde.something" too)
    let icon = plugin.get("Icon").and_then(Value::as_str).unwrap_or_default();
    let icon = match inside(directory, icon) {
        Some(path) if path.is_file() => path.display().to_string(),
        _ => icon.to_string(),
    };
    let preview = root
        .get("X-Maia-Preview")
        .and_then(Value::as_str)
        .and_then(|p| inside(directory, p))
        .filter(|p| p.is_file())
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let form_factors = plugin
        .get("FormFactors")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    Ok(Frontend {
        id: id.to_string(),
        name,
        description: localized(plugin, "Description", languages),
        icon,
        preview,
        form_factors,
        version: plugin.get("Version").and_then(Value::as_str).unwrap_or_default().to_string(),
        directory: directory.to_path_buf(),
        entry,
    })
}

/// The frontends of these directories, by name; and what was wrong with the others (for the log).
/// A frontend of an earlier directory hides one of the same id in a later one.
pub fn scan(dirs: &[PathBuf], languages: &[String]) -> (Vec<Frontend>, Vec<String>) {
    let mut frontends: Vec<Frontend> = Vec::new();
    let mut problems = Vec::new();
    for dir in dirs {
        let Ok(read_dir) = std::fs::read_dir(dir) else { continue };
        let mut subdirs: Vec<PathBuf> = read_dir.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        subdirs.sort();
        for subdir in subdirs {
            if !subdir.join("metadata.json").exists() {
                continue;
            }
            match read(&subdir, languages) {
                Ok(frontend) if frontends.iter().any(|f| f.id == frontend.id) => {
                    problems.push(format!("{}: {} is there already", subdir.display(), frontend.id));
                }
                Ok(frontend) => frontends.push(frontend),
                Err(problem) => problems.push(problem),
            }
        }
    }
    frontends.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    (frontends, problems)
}

/// The frontend a session starts with: the user's choice, else session.toml's default, else the
/// first one; none when none is installed
pub fn starting<'a>(frontends: &'a [Frontend], chosen: Option<&str>, default: &str) -> Option<&'a Frontend> {
    let find = |id: &str| frontends.iter().find(|f| f.id == id);
    chosen.and_then(find).or_else(|| find(default)).or_else(|| frontends.first())
}

// --- The user's settings: maia-session-service.json ---

/// The settings of the session service: the one file of the process in the settings of the Maia
/// version ($MAIA_CONFIG_DIR/maia-session-service.json). Written whole, through a temporary file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The frontend the user chose last ("" none yet)
    pub frontend: String,
}

pub fn settings_file(config_dir: &Path) -> PathBuf {
    config_dir.join("maia-session-service.json")
}

/// The settings; missing or broken: the defaults (a broken file is said in the log)
pub fn load_settings(path: &Path) -> (Settings, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(format!("{}: {error}", path.display()))),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Settings::default(), None),
        Err(error) => (Settings::default(), Some(format!("{}: {error}", path.display()))),
    }
}

/// Written whole through a temporary file: a crash never leaves half a file
pub fn save_settings(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let temporary = path.with_extension("json.new");
    std::fs::write(&temporary, text + "\n")?;
    std::fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("maia-frontends-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A frontend directory with a metadata.json and its entry
    fn frontend(root: &Path, directory: &str, metadata: &str) -> PathBuf {
        let path = root.join(directory);
        std::fs::create_dir_all(path.join("shell")).unwrap();
        std::fs::write(path.join("shell/Main.qml"), "import QtQuick\nItem {}\n").unwrap();
        std::fs::write(path.join("metadata.json"), metadata).unwrap();
        path
    }

    fn metadata(id: &str, name: &str) -> String {
        format!(r#"{{ "KPlugin": {{ "Id": "{id}", "Name": "{name}" }}, "X-Maia-Entry": "shell/Main.qml" }}"#)
    }

    #[test]
    fn ids() {
        assert!(valid_id("org.maia.lumen"));
        assert!(valid_id("org.maia.ubuntu-24_04"));
        for bad in ["lumen", "Org.maia.lumen", "org..lumen", "org.maia.", ".org", "org.maia/lumen", "org maia", ""] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn a_frontend_from_its_metadata() {
        let root = dir("metadata");
        let path = frontend(&root, "Lumen", r#"{
            "KPlugin": {
                "Id": "org.maia.lumen", "Name": "Lumen", "Name[pl]": "Lumen (pl)",
                "Description": "A desktop", "Description[de_DE]": "Ein Desktop",
                "Icon": "assets/icon.svg", "Version": "0.2.0", "FormFactors": ["desktop", "tablet"]
            },
            "X-Maia-Entry": "shell/Main.qml",
            "X-Maia-Preview": "assets/preview.png",
            "X-Maia-Something": 1
        }"#);
        std::fs::create_dir_all(path.join("assets")).unwrap();
        std::fs::write(path.join("assets/preview.png"), "png").unwrap();
        std::fs::write(path.join("assets/icon.svg"), "svg").unwrap();
        let languages = ["de_DE".to_string(), "de".to_string(), "pl".to_string()];
        let f = read(&path, &languages).unwrap();
        assert_eq!(f.id, "org.maia.lumen");
        // The first language that has it, each key on its own
        assert_eq!(f.name, "Lumen (pl)");
        assert_eq!(f.description, "Ein Desktop");
        assert_eq!(f.icon, path.join("assets/icon.svg").display().to_string());
        assert_eq!(f.preview, path.join("assets/preview.png").display().to_string());
        assert_eq!(f.form_factors, ["desktop", "tablet"]);
        assert_eq!(f.version, "0.2.0");
        assert_eq!(f.entry, path.join("shell/Main.qml"));
        // Without the languages: the plain keys; an icon name stays a name
        let f = parse(&metadata("org.maia.x", "X").replace("\"Name\": \"X\"", "\"Name\": \"X\", \"Icon\": \"preferences-desktop\""), &path, &[]).unwrap();
        assert_eq!((f.name.as_str(), f.icon.as_str(), f.preview.as_str()), ("X", "preferences-desktop", ""));
    }

    #[test]
    fn broken_metadata_is_no_frontend() {
        let root = dir("broken");
        let path = frontend(&root, "X", "{}");
        let check = |text: &str, problem: &str| {
            let error = parse(text, &path, &[]).unwrap_err();
            assert!(error.contains(problem), "{text}: {error}");
        };
        check("not json", "expected");
        check(r#"{ "X-Maia-Entry": "shell/Main.qml" }"#, "no KPlugin");
        check(r#"{ "KPlugin": { "Name": "X" }, "X-Maia-Entry": "shell/Main.qml" }"#, "no KPlugin.Id");
        check(r#"{ "KPlugin": { "Id": "Lumen", "Name": "X" }, "X-Maia-Entry": "shell/Main.qml" }"#, "is not an id");
        check(r#"{ "KPlugin": { "Id": "org.maia.x" }, "X-Maia-Entry": "shell/Main.qml" }"#, "no KPlugin.Name");
        check(r#"{ "KPlugin": { "Id": "org.maia.x", "Name": "X" } }"#, "no X-Maia-Entry");
        check(r#"{ "KPlugin": { "Id": "org.maia.x", "Name": "X" }, "X-Maia-Entry": "shell/Missing.qml" }"#, "does not exist");
        // Out of the frontend's directory
        check(r#"{ "KPlugin": { "Id": "org.maia.x", "Name": "X" }, "X-Maia-Entry": "../X/shell/Main.qml" }"#, "not a path inside");
        check(r#"{ "KPlugin": { "Id": "org.maia.x", "Name": "X" }, "X-Maia-Entry": "/etc/passwd" }"#, "not a path inside");
    }

    #[test]
    fn the_frontends_of_the_directories() {
        let (first, second) = (dir("scan-1"), dir("scan-2"));
        frontend(&first, "Lumen", &metadata("org.maia.lumen", "Lumen"));
        frontend(&first, "Broken", "{");
        std::fs::create_dir_all(first.join("NoMetadata/shell")).unwrap();
        frontend(&second, "Ubuntu 24.04", &metadata("org.maia.ubuntu", "Ubuntu 24.04"));
        frontend(&second, "Lumen", &metadata("org.maia.lumen", "Lumen (later)"));
        frontend(&second, "Console", &metadata("org.maia.console", "console"));
        let (frontends, problems) = scan(&[first.clone(), second.clone(), dir("scan-missing").join("x")], &[]);
        // By name, whatever the case; the first directory's Lumen
        let names: Vec<&str> = frontends.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["console", "Lumen", "Ubuntu 24.04"]);
        assert_eq!(frontends[1].directory, first.join("Lumen"));
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("Broken")));
        assert!(problems.iter().any(|p| p.contains("org.maia.lumen is there already")));
    }

    #[test]
    fn the_frontend_a_session_starts_with() {
        let root = dir("starting");
        let (all, _) = {
            frontend(&root, "A", &metadata("org.maia.a", "A"));
            frontend(&root, "B", &metadata("org.maia.b", "B"));
            scan(std::slice::from_ref(&root), &[])
        };
        let id = |f: Option<&Frontend>| f.map(|f| f.id.clone());
        assert_eq!(id(starting(&all, Some("org.maia.b"), "org.maia.a")), Some("org.maia.b".into()));
        // The choice is not installed (any more): the default, else the first
        assert_eq!(id(starting(&all, Some("org.maia.gone"), "org.maia.b")), Some("org.maia.b".into()));
        assert_eq!(id(starting(&all, None, "org.maia.gone")), Some("org.maia.a".into()));
        assert_eq!(id(starting(&[], Some("org.maia.a"), "org.maia.a")), None);
    }

    /// Maia's own frontends, as installed: every one readable, with the ids the users' settings use
    #[test]
    fn maias_frontends() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../frontends");
        let (frontends, problems) = scan(&[dir], &[]);
        assert!(problems.is_empty(), "{problems:?}");
        let ids: Vec<&str> = frontends.iter().map(|f| f.id.as_str()).collect();
        for id in ["org.maia.lumen", "org.maia.maia", "org.maia.ubuntu", "org.maia.xpluna", "org.maia.console", "org.maia.watch"] {
            assert!(ids.contains(&id), "{id} in {ids:?}");
        }
        assert!(frontends.iter().all(|f| f.entry.ends_with("shell/Main.qml") && !f.form_factors.is_empty()));
    }

    #[test]
    fn the_settings_file() {
        let root = dir("settings");
        let path = settings_file(&root.join("maia/0.2.0"));
        assert_eq!(load_settings(&path), (Settings::default(), None));
        save_settings(&path, &Settings { frontend: "org.maia.maia".into() }).unwrap();
        assert_eq!(load_settings(&path).0.frontend, "org.maia.maia");
        assert!(!path.with_extension("json.new").exists());
        // Unknown keys of a later version, missing keys: no harm
        std::fs::write(&path, r#"{ "later": true }"#).unwrap();
        assert_eq!(load_settings(&path), (Settings::default(), None));
        std::fs::write(&path, "{ broken").unwrap();
        let (settings, problem) = load_settings(&path);
        assert_eq!(settings, Settings::default());
        assert!(problem.is_some());
    }
}
