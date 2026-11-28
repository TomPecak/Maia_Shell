//! One entry of a folder as the contract has it: the file system's facts, its type (mime.rs), its
//! icons, and whether the user may change it. Blocking (a stat, sometimes a look at the content):
//! called on blocking threads only.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::files_capnp::{PlaceKind, entry};
use crate::mime::MimeDb;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryInfo {
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub is_hidden: bool,
    pub size: u64,
    pub modified: i64,
    pub mime_type: String,
    pub type_name: String,
    pub icon_name: String,
    pub generic_icon_name: String,
    pub location: String,
    pub can_write: bool,
    pub is_executable: bool,
    pub symlink_target: String,
}

/// The home folder and the user's XDG folders (Documents, Downloads…): their own icons
pub struct SpecialFolders {
    folders: HashMap<PathBuf, (PlaceKind, &'static str)>,
    pub home: PathBuf,
}

impl SpecialFolders {
    pub fn new() -> SpecialFolders {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let mut folders = HashMap::new();
        let candidates = [
            (dirs::desktop_dir(), PlaceKind::Desktop, "user-desktop"),
            (dirs::document_dir(), PlaceKind::Documents, "folder-documents"),
            (dirs::download_dir(), PlaceKind::Downloads, "folder-download"),
            (dirs::audio_dir(), PlaceKind::Music, "folder-music"),
            (dirs::picture_dir(), PlaceKind::Pictures, "folder-pictures"),
            (dirs::video_dir(), PlaceKind::Videos, "folder-videos"),
            (dirs::template_dir(), PlaceKind::Templates, "folder-templates"),
            (dirs::public_dir(), PlaceKind::PublicShare, "folder-publicshare"),
        ];
        for (path, kind, icon) in candidates {
            // An XDG folder that is not set up is the home folder itself: no place of its own
            if let Some(path) = path.filter(|p| *p != home) {
                folders.insert(path, (kind, icon));
            }
        }
        folders.insert(home.clone(), (PlaceKind::Home, "user-home"));
        SpecialFolders { folders, home }
    }

    pub fn icon(&self, path: &Path) -> Option<&'static str> {
        self.folders.get(path).map(|(_, icon)| *icon)
    }

    /// Home first, then the XDG folders in the order of the sidebars people know
    pub fn places(&self) -> Vec<(PathBuf, PlaceKind, &'static str)> {
        let order = [
            PlaceKind::Home,
            PlaceKind::Desktop,
            PlaceKind::Documents,
            PlaceKind::Downloads,
            PlaceKind::Music,
            PlaceKind::Pictures,
            PlaceKind::Videos,
            PlaceKind::Templates,
            PlaceKind::PublicShare,
        ];
        let mut places: Vec<_> = self.folders.iter().map(|(p, (k, i))| (p.clone(), *k, *i)).collect();
        places.sort_by_key(|(_, kind, _)| order.iter().position(|k| k == kind));
        places
    }
}

impl Default for SpecialFolders {
    fn default() -> Self {
        SpecialFolders::new()
    }
}

/// Whether the user may change what lies in `dir` (rename, move away, put in the trash)
pub fn writable(dir: &Path) -> bool {
    rustix::fs::access(dir, rustix::fs::Access::WRITE_OK).is_ok()
}

/// The entry `name` in `dir`; None when it went away meanwhile. `dir_writable`: writable(dir),
/// asked once for a whole folder.
pub fn stat(dir: &Path, name: &str, dir_writable: bool, special: &SpecialFolders, mime: &MimeDb) -> Option<EntryInfo> {
    let path = dir.join(name);
    let link = fs::symlink_metadata(&path).ok()?;
    let is_symlink = link.file_type().is_symlink();
    // A link counts as what it points to; a broken one as a file
    let meta = if is_symlink { fs::metadata(&path).unwrap_or_else(|_| link.clone()) } else { link };
    let is_dir = meta.is_dir();
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let is_executable = !is_dir && meta.permissions().mode() & 0o111 != 0;
    let size = if is_dir { 0 } else { meta.len() };

    let (mime_type, icon_name) = if is_dir {
        let icon = special.icon(&path).unwrap_or("folder");
        ("inode/directory".to_string(), icon.to_string())
    } else {
        let mime_type = mime.type_of_file(&path, name, size, is_executable);
        let icon = mime.icon(&mime_type);
        (mime_type, icon)
    };
    Some(EntryInfo {
        name: name.to_string(),
        is_dir,
        is_symlink,
        is_hidden: name.starts_with('.'),
        size,
        modified,
        type_name: mime.name(&mime_type),
        generic_icon_name: mime.generic_icon(&mime_type),
        mime_type,
        icon_name,
        location: dir.to_string_lossy().into_owned(),
        can_write: dir_writable,
        is_executable,
        symlink_target: if is_symlink { fs::read_link(&path).map(|t| t.to_string_lossy().into_owned()).unwrap_or_default() } else { String::new() },
    })
}

/// The entry at `path` (its folder asked for writability)
pub fn stat_path(path: &Path, special: &SpecialFolders, mime: &MimeDb) -> Option<EntryInfo> {
    let dir = path.parent()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    stat(dir, &name, writable(dir), special, mime)
}

pub fn write(mut b: entry::Builder, e: &EntryInfo) {
    b.set_name(&e.name);
    b.set_is_dir(e.is_dir);
    b.set_is_symlink(e.is_symlink);
    b.set_is_hidden(e.is_hidden);
    b.set_size(e.size);
    b.set_modified(e.modified);
    b.set_mime_type(&e.mime_type);
    b.set_type_name(&e.type_name);
    b.set_icon_name(&e.icon_name);
    b.set_generic_icon_name(&e.generic_icon_name);
    b.set_location(&e.location);
    b.set_can_write(e.can_write);
    b.set_is_executable(e.is_executable);
    b.set_symlink_target(&e.symlink_target);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_of_a_folder() {
        let dir = std::env::temp_dir().join(format!("maia-files-entry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), "hello").unwrap();
        std::fs::write(dir.join(".hidden"), "x").unwrap();
        std::os::unix::fs::symlink("a.txt", dir.join("link")).unwrap();
        std::os::unix::fs::symlink("gone", dir.join("broken")).unwrap();
        std::fs::write(dir.join("run.sh"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
        let special = SpecialFolders::new();
        let mime = MimeDb::load(&[PathBuf::from("/usr/share")], vec!["en".into()]);
        let w = writable(&dir);
        assert!(w);

        let file = stat(&dir, "a.txt", w, &special, &mime).unwrap();
        assert_eq!((file.size, file.is_dir, file.is_hidden), (5, false, false));
        assert!(file.can_write && !file.is_executable);
        let folder = stat(&dir, "sub", w, &special, &mime).unwrap();
        assert_eq!((folder.mime_type.as_str(), folder.icon_name.as_str(), folder.size), ("inode/directory", "folder", 0));
        assert!(stat(&dir, ".hidden", w, &special, &mime).unwrap().is_hidden);
        let link = stat(&dir, "link", w, &special, &mime).unwrap();
        assert!(link.is_symlink && !link.is_dir);
        assert_eq!((link.symlink_target.as_str(), link.size), ("a.txt", 5));
        let broken = stat(&dir, "broken", w, &special, &mime).unwrap();
        assert!(broken.is_symlink);
        assert!(stat(&dir, "run.sh", w, &special, &mime).unwrap().is_executable);
        assert!(stat(&dir, "missing", w, &special, &mime).is_none());
        assert!(!writable(Path::new("/proc")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
