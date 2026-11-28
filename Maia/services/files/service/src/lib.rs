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
//!                                                     ├──► system.rs   drives, recent files
//!                                                     └──► bookmarks.rs places and bookmarks (KDE's user-places.xbel)
//!   entry.rs: one entry (stat, its type from mime.rs: shared-mime-info, names, icons)
//! ```
//!
//! One thread for the event loop (tokio current_thread; Cap'n Proto objects are not Send); the
//! disk only on blocking threads, so a slow drive never holds up the other clients.

#![forbid(unsafe_code)]

pub mod files_capnp {
    include!(concat!(env!("OUT_DIR"), "/files_capnp.rs"));
}

pub mod bookmarks;
pub mod entry;
// The type database, shared with the apps service
pub use maia_mime as mime;
pub use maia_mime::{data_dirs, languages};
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
    /// One change of the file of places at a time (read, change, replace)
    pub places_lock: std::sync::Mutex<()>,
}

impl Context {
    /// Reads the type database. Blocking (a few ms).
    pub fn load() -> Context {
        Context {
            special: entry::SpecialFolders::new(),
            mime: mime::MimeDb::load(&data_dirs(), languages()),
            places_lock: std::sync::Mutex::new(()),
        }
    }
}
