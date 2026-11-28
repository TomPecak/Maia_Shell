//! What the system says: the places (home and the XDG folders), the mounted drives, the recent
//! files. Blocking: called on blocking threads.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::Context;
use crate::entry::{self, EntryInfo};
use crate::files_capnp::PlaceKind;

pub struct Place {
    pub name: String,
    pub path: String,
    pub icon_name: String,
    pub kind: PlaceKind,
}

/// Home, then the XDG folders that exist (their names as the user named them)
pub fn places(context: &Context) -> Vec<Place> {
    context
        .special
        .places()
        .into_iter()
        .filter(|(path, _, _)| path.is_dir())
        .map(|(path, kind, icon)| Place {
            name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into()),
            path: path.to_string_lossy().into_owned(),
            icon_name: icon.to_string(),
            kind,
        })
        .collect()
}

pub struct Drive {
    pub name: String,
    pub mount_point: String,
    pub device: String,
    pub fs_type: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
    pub is_root: bool,
}

const REAL_FILESYSTEMS: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk", "zfs", "bcachefs",
];

/// The mounted file systems of disks (no pseudo file systems, snaps or boot partitions). The root
/// is always one, also an overlay of a live system.
pub fn drives() -> Vec<Drive> {
    let labels = disk_labels();
    let mounts = fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut seen_devices = Vec::new();
    let mut result = Vec::new();
    for line in mounts.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 3 {
            continue;
        }
        let device = unescape_mount(fields[0]);
        let mount_point = unescape_mount(fields[1]);
        let fs_type = fields[2].to_string();
        let is_root = mount_point == "/";
        if (!is_root && !REAL_FILESYSTEMS.contains(&fs_type.as_str()))
            || mount_point.starts_with("/snap")
            || mount_point.starts_with("/boot")
            || mount_point.starts_with("/var/snap")
            || seen_devices.contains(&device)
        {
            continue;
        }
        seen_devices.push(device.clone());
        let (total, free) = disk_space(&mount_point);
        let removable = mount_point.starts_with("/media") || mount_point.starts_with("/run/media");
        let canonical = fs::canonicalize(&device).unwrap_or_else(|_| PathBuf::from(&device));
        let name = labels.get(&canonical).cloned().unwrap_or_else(|| {
            if is_root {
                "System".into()
            } else {
                Path::new(&mount_point).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| mount_point.clone())
            }
        });
        result.push(Drive { name, mount_point, device, fs_type, total, free, removable, is_root });
    }
    result
}

fn disk_labels() -> HashMap<PathBuf, String> {
    let mut labels = HashMap::new();
    if let Ok(entries) = fs::read_dir("/dev/disk/by-label") {
        for entry in entries.flatten() {
            if let Ok(target) = fs::canonicalize(entry.path()) {
                labels.insert(target, unescape_mount(&entry.file_name().to_string_lossy()));
            }
        }
    }
    labels
}

/// /proc/mounts and /dev/disk/by-label write a space and the like as \040 (octal)
fn unescape_mount(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 4 <= bytes.len() && text.is_char_boundary(i + 4) {
            let code = &text[i + 1..i + 4];
            if let Ok(value) = u8::from_str_radix(code, 8) {
                out.push(value);
                i += 4;
                continue;
            }
            if code.starts_with('x') {
                if let Ok(value) = u8::from_str_radix(&text[i + 2..i + 4], 16) {
                    out.push(value);
                    i += 4;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Bytes in all, and bytes the user can write
fn disk_space(path: &str) -> (u64, u64) {
    match rustix::fs::statvfs(path) {
        Ok(s) => (s.f_blocks * s.f_frsize, s.f_bavail * s.f_frsize),
        Err(_) => (0, 0),
    }
}

/// Recently used files (~/.local/share/recently-used.xbel, the freedesktop.org standard) that
/// still exist, the newest first. Blocking.
pub fn recent(limit: usize, context: &Context) -> Vec<EntryInfo> {
    let Some(data) = dirs::data_dir() else { return Vec::new() };
    let Ok(xml) = fs::read_to_string(data.join("recently-used.xbel")) else { return Vec::new() };

    let mut items: Vec<(i64, PathBuf)> = Vec::new();
    for chunk in xml.split("<bookmark ").skip(1) {
        let tag = chunk.split('>').next().unwrap_or("");
        let (Some(href), Some(modified)) = (attribute(tag, "href"), attribute(tag, "modified")) else { continue };
        let Some(path) = href.strip_prefix("file://") else { continue };
        let path = PathBuf::from(percent_decode(path));
        if path.is_file() {
            items.push((parse_iso8601(&modified).unwrap_or(0), path));
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.0));
    items.dedup_by(|a, b| a.1 == b.1);

    items
        .into_iter()
        .take(limit)
        .filter_map(|(_, path)| {
            let dir = path.parent()?;
            let name = path.file_name()?.to_string_lossy().into_owned();
            entry::stat(dir, &name, entry::writable(dir), &context.special, &context.mime)
        })
        .collect()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let start = tag.find(&format!("{}=\"", name))? + name.len() + 2;
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].replace("&amp;", "&").replace("&apos;", "'").replace("&quot;", "\""))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// "2026-10-19T12:34:56.123456Z" -> ms since 1970 (UTC)
fn parse_iso8601(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>());
    let (year, month, day) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let time = time.trim_end_matches('Z');
    let mut t = time.split(':');
    let hour: i64 = t.next()?.parse().ok()?;
    let minute: i64 = t.next()?.parse().ok()?;
    let seconds: f64 = t.next()?.parse().ok()?;
    // Days since 1970-01-01 ("days from civil")
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(((days * 86400 + hour * 3600 + minute * 60) as f64 * 1000.0 + seconds * 1000.0) as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaped_mount_points_and_dates() {
        assert_eq!(unescape_mount("/media/a/My\\040Stick"), "/media/a/My Stick");
        assert_eq!(percent_decode("/home/a/Zdj%C4%99cia/x%20y.jpg"), "/home/a/Zdjęcia/x y.jpg");
        assert_eq!(parse_iso8601("1970-01-02T00:00:01.5Z"), Some(86_401_500));
    }

    #[test]
    fn the_root_is_a_drive() {
        let drives = drives();
        let root = drives.iter().find(|d| d.is_root).expect("the root");
        assert!(root.total > 0 && root.free <= root.total);
    }
}
