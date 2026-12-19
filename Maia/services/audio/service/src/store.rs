//! Maia's own audio settings, in the service's settings file `$MAIA_CONFIG_DIR/maia-audio-service.json`
//! (one file per process). The volumes and the default devices are the sound server's to remember
//! (WirePlumber), not ours.
//!
//! ```json
//! { "overAmplification": false }
//! ```
//!
//! Read once at the start; written whole through a temporary file and a rename (never half a
//! file), off the event loop's way (tokio::fs).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub over_amplification: bool,
}

/// $MAIA_AUDIO_SETTINGS, else $MAIA_CONFIG_DIR, else $XDG_CONFIG_HOME/maia/<version> (the session
/// sets $MAIA_CONFIG_DIR)
pub fn default_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("MAIA_AUDIO_SETTINGS") {
        return Some(PathBuf::from(path));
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
    Some(dir.join("maia-audio-service.json"))
}

pub struct Store {
    path: Option<PathBuf>,
    pub settings: Settings,
}

impl Store {
    /// Nothing read, nothing written (tests)
    pub fn in_memory() -> Store {
        Store { path: None, settings: Settings::default() }
    }

    /// Reads the file (missing or broken: the defaults; the next change writes it anew)
    pub fn open(path: &Path) -> Store {
        let settings = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                eprintln!("maia-audio-service: {} is not readable ({error}); the defaults", path.display());
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        Store { path: Some(path.to_path_buf()), settings }
    }

    /// The settings changed: written in the background
    pub fn save(&self) {
        let Some(path) = self.path.clone() else { return };
        let Ok(text) = serde_json::to_vec_pretty(&self.settings) else { return };
        tokio::task::spawn_local(async move {
            if let Err(error) = write(&path, &text).await {
                eprintln!("maia-audio-service: writing {}: {error}", path.display());
            }
        });
    }
}

async fn write(path: &Path, text: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    let temporary = path.with_extension("json.tmp");
    tokio::fs::write(&temporary, text).await?;
    tokio::fs::rename(&temporary, path).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_broken_files_are_the_defaults() {
        let dir = std::env::temp_dir().join(format!("maia-audio-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("maia-audio-service.json");
        assert_eq!(Store::open(&path).settings, Settings::default());
        std::fs::write(&path, b"{ not json").unwrap();
        assert_eq!(Store::open(&path).settings, Settings::default());
        std::fs::write(&path, br#"{ "overAmplification": true }"#).unwrap();
        assert!(Store::open(&path).settings.over_amplification);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn written_whole() {
        let dir = std::env::temp_dir().join(format!("maia-audio-store-w-{}", std::process::id()));
        let path = dir.join("maia-audio-service.json");
        let mut store = Store::open(&path);
        store.settings.over_amplification = true;
        let local = tokio::task::LocalSet::new();
        local.run_until(async { store.save() }).await;
        local.await;
        assert!(Store::open(&path).settings.over_amplification);
        assert!(!path.with_extension("json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
