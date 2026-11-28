//! Maia files service (maia-files-service).
//!
//! The user's files for the shells and Maia's apps: folders and their changes, search, places,
//! drives, recent files, the trash, and the operations as jobs with progress. The only part of
//! the session that changes files for them; a file manager only draws.
//!
//! ```text
//!   file manager ──Cap'n Proto: FileService──► rpc.rs ──► watch.rs  folders (inotify), search
//!   (Maia.Files)  ◄── batches, changes, progress ──┘  ├──► ops.rs    new folder, rename, copy, move
//!                                                     ├──► trash.rs  the freedesktop trash
//!                                                     └──► system.rs places, drives, recent files
//!   entry.rs: one entry (stat, its type from mime.rs: shared-mime-info, names, icons)
//! ```
//!
//! One thread for the event loop (tokio current_thread; Cap'n Proto objects are not Send); the
//! disk only on blocking threads, so a slow drive never holds up the other clients.

#![forbid(unsafe_code)]

pub mod files_capnp {
    include!(concat!(env!("OUT_DIR"), "/files_capnp.rs"));
}

pub mod entry;
pub mod mime;
pub mod ops;
pub mod rpc;
pub mod subscription;
pub mod system;
pub mod trash;
pub mod watch;

/// What every request reads: the special folders and the type database
pub struct Context {
    pub special: entry::SpecialFolders,
    pub mime: mime::MimeDb,
}

impl Context {
    /// Reads the type database. Blocking (a few ms).
    pub fn load() -> Context {
        Context { special: entry::SpecialFolders::new(), mime: mime::MimeDb::load(&data_dirs(), languages()) }
    }
}

/// The data directories, as the session sets them
pub fn data_dirs() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    let mut dirs: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    dirs.extend(home);
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for dir in system.split(':').filter(|d| !d.is_empty()).map(PathBuf::from) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The session's languages, the preferred first ("pl_PL.UTF-8" gives "pl_PL" and "pl")
pub fn languages() -> Vec<String> {
    let get = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| get(v)).unwrap_or_default();
    let mut values: Vec<String> = Vec::new();
    if !matches!(locale.as_str(), "" | "C" | "POSIX") {
        values.extend(get("LANGUAGE").unwrap_or_default().split(':').map(str::to_string));
    }
    values.push(locale);
    let mut list: Vec<String> = Vec::new();
    for value in &values {
        let locale = value.split(['.', '@']).next().unwrap_or("");
        if locale.is_empty() || locale == "C" || locale == "POSIX" {
            continue;
        }
        let language = locale.split('_').next().unwrap_or(locale);
        for candidate in [locale, language] {
            if !list.iter().any(|l| l == candidate) {
                list.push(candidate.to_string());
            }
        }
    }
    list
}
