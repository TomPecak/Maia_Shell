//! The remembered layouts: one per set of screens, in the service's own settings file
//! `$MAIA_CONFIG_DIR/maia-displays-service.json` (one file per process).
//!
//! ```json
//! { "layouts": [ { "set": ["BOE 0x0A7C eDP-1", "Dell Inc. DELL U2725QE 29JM934"],
//!                  "primary": "Dell Inc. DELL U2725QE 29JM934",
//!                  "outputs": { "Dell Inc. DELL U2725QE 29JM934": { "enabled": true, "width": 3840, … } } } ] }
//! ```
//!
//! Read once at the start; written whole through a temporary file and a rename (never half a
//! file), off the event loop's way (tokio::fs).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::layout::Layout;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    set: Vec<String>,
    #[serde(flatten)]
    layout: Layout,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    layouts: Vec<Entry>,
}

#[derive(Clone, Debug)]
pub struct Store {
    path: Option<PathBuf>,
    file: File,
}

/// $MAIA_CONFIG_DIR, else $XDG_CONFIG_HOME/maia/<version> (the session sets the first)
pub fn default_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("MAIA_DISPLAYS_SETTINGS") {
        return Some(PathBuf::from(dir));
    }
    let dir = match std::env::var_os("MAIA_CONFIG_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => {
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
            config.join("maia").join(option_env!("MAIA_VERSION").unwrap_or("dev"))
        }
    };
    Some(dir.join("maia-displays-service.json"))
}

impl Store {
    /// Nothing remembered, nothing written (tests)
    pub fn in_memory() -> Store {
        Store { path: None, file: File::default() }
    }

    /// Reads the file (missing or broken: nothing remembered; the next change writes it anew)
    pub fn open(path: &Path) -> Store {
        let file = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                eprintln!("maia-displays-service: {} is not readable ({error}); starting with no layouts", path.display());
                File::default()
            }),
            Err(_) => File::default(),
        };
        Store { path: Some(path.to_path_buf()), file }
    }

    pub fn get(&self, set: &[String]) -> Option<Layout> {
        self.file.layouts.iter().find(|e| e.set == set).map(|e| e.layout.clone())
    }

    pub fn contains(&self, set: &[String]) -> bool {
        self.file.layouts.iter().any(|e| e.set == set)
    }

    /// Remembers the layout of a set; writes the file in the background
    pub fn put(&mut self, set: Vec<String>, layout: Layout) {
        match self.file.layouts.iter_mut().find(|e| e.set == set) {
            Some(entry) if entry.layout == layout => return,
            Some(entry) => entry.layout = layout,
            None => self.file.layouts.push(Entry { set, layout }),
        }
        self.save();
    }

    fn save(&self) {
        let Some(path) = self.path.clone() else { return };
        let Ok(text) = serde_json::to_vec_pretty(&self.file) else { return };
        tokio::task::spawn(async move {
            if let Err(error) = write(&path, &text).await {
                eprintln!("maia-displays-service: writing {}: {error}", path.display());
            }
        });
    }
}

async fn write(path: &Path, text: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let temporary = path.with_extension("json.new");
    tokio::fs::write(&temporary, text).await?;
    tokio::fs::rename(&temporary, path).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::OutputConfig;
    use crate::model::Transform;

    fn layout(primary: &str) -> Layout {
        let mut l = Layout { primary: primary.into(), ..Default::default() };
        l.outputs.insert(
            primary.into(),
            OutputConfig { enabled: true, width: 1920, height: 1080, refresh: 60000, x: 0, y: 0, scale: 1.0, transform: Transform::Normal },
        );
        l
    }

    #[tokio::test(flavor = "current_thread")]
    async fn remembers_per_set_and_writes_the_file() {
        let dir = std::env::temp_dir().join(format!("maia-displays-store-{}", std::process::id()));
        let path = dir.join("maia-displays-service.json");
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&path);
        assert!(store.get(&["A".into()]).is_none());
        store.put(vec!["A".into()], layout("A"));
        store.put(vec!["A".into(), "B".into()], layout("B"));
        assert_eq!(store.get(&["A".into()]).unwrap().primary, "A");
        // Written in the background: wait for it
        for _ in 0..100 {
            if Store::open(&path).contains(&["A".into(), "B".into()]) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let again = Store::open(&path);
        assert_eq!(again.get(&["A".into(), "B".into()]).unwrap().primary, "B");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"layouts\"") && text.contains("\"set\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_file_is_nothing_remembered() {
        let dir = std::env::temp_dir().join(format!("maia-displays-broken-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("maia-displays-service.json");
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(Store::open(&path).get(&["A".into()]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
