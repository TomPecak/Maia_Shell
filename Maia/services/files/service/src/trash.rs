//! The trash, as the freedesktop.org specification has it (the trash crate): every trash of the
//! user's drives ($XDG_DATA_HOME/Trash, $topdir/.Trash-$uid). Into it, out of it, empty it, and
//! its content followed: read again when one of its folders changes (gathered for a moment).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify::{RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::Context;
use crate::entry::{self, EntryInfo};
use crate::files_capnp::{trash_listener, trashed_entry};
use crate::ops::Port;
use crate::subscription::Cancel;

const SETTLE: Duration = Duration::from_millis(150);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trashed {
    pub entry: EntryInfo,
    pub id: String,
    pub original_path: String,
    pub deleted: i64,
}

/// The file of an item in its trash: <trash>/info/x.trashinfo → <trash>/files/x
fn file_of(id: &Path) -> Option<PathBuf> {
    let info_dir = id.parent()?;
    let trash = info_dir.parent()?;
    let stem = id.file_name()?.to_string_lossy().strip_suffix(".trashinfo")?.to_string();
    Some(trash.join("files").join(stem))
}

/// What is in the trash now. Blocking.
pub fn list(context: &Context) -> Vec<Trashed> {
    let Ok(items) = trash::os_limited::list() else { return Vec::new() };
    items
        .into_iter()
        .filter_map(|item| {
            let id = PathBuf::from(&item.id);
            let file = file_of(&id)?;
            let mut entry = entry::stat_path(&file, &context.special, &context.mime)?;
            // As the user knows it: its own name and where it came from
            entry.name = item.name.to_string_lossy().into_owned();
            entry.location = item.original_parent.to_string_lossy().into_owned();
            Some(Trashed {
                original_path: item.original_path().to_string_lossy().into_owned(),
                id: item.id.to_string_lossy().into_owned(),
                deleted: item.time_deleted.max(0) * 1000,
                entry,
            })
        })
        .collect()
}

fn write(mut b: trashed_entry::Builder, t: &Trashed) {
    entry::write(b.reborrow().init_entry(), &t.entry);
    b.set_id(&t.id);
    b.set_original_path(&t.original_path);
    b.set_deleted(t.deleted);
}

/// The trash's content to `listener`, then its changes, while the client keeps the subscription
pub fn watch(listener: trash_listener::Client, context: Arc<Context>, cancel: Arc<Cancel>) {
    tokio::task::spawn_local(async move {
        let (tx, mut rx) = mpsc::unbounded_channel::<()>();
        // The trash folders that exist: their files and info folders change with every item
        let folders: Vec<PathBuf> = trash::os_limited::trash_folders().map(|f| f.into_iter().collect()).unwrap_or_default();
        let home_trash = dirs::data_dir().map(|d| d.join("Trash"));
        let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            if result.is_ok() {
                let _ = tx.send(());
            }
        })
        .ok();
        if let Some(watcher) = watcher.as_mut() {
            for folder in folders.iter().chain(home_trash.iter()) {
                let _ = std::fs::create_dir_all(folder.join("info"));
                let _ = watcher.watch(&folder.join("info"), RecursiveMode::NonRecursive);
            }
        }
        let read = |context: Arc<Context>| async move { tokio::task::spawn_blocking(move || list(&context)).await.unwrap_or_default() };

        let mut current = read(context.clone()).await;
        let mut request = listener.snapshot_request();
        {
            let mut entries = request.get().init_entries(current.len() as u32);
            for (i, t) in current.iter().enumerate() {
                write(entries.reborrow().get(i as u32), t);
            }
        }
        if request.send().promise.await.is_err() {
            return;
        }
        loop {
            tokio::select! {
                _ = cancel.cancelled() => return,
                event = rx.recv() => if event.is_none() { return },
            }
            tokio::time::sleep(SETTLE).await;
            while rx.try_recv().is_ok() {}
            let now = read(context.clone()).await;
            let before: HashMap<&str, &Trashed> = current.iter().map(|t| (t.id.as_str(), t)).collect();
            let ids: HashSet<&str> = now.iter().map(|t| t.id.as_str()).collect();
            let added: Vec<&Trashed> = now.iter().filter(|t| before.get(t.id.as_str()) != Some(t)).collect();
            let removed: Vec<&str> = current.iter().map(|t| t.id.as_str()).filter(|id| !ids.contains(id)).collect();
            if !added.is_empty() || !removed.is_empty() {
                let mut request = listener.changes_request();
                {
                    let mut list = request.get().init_added(added.len() as u32);
                    for (i, t) in added.iter().enumerate() {
                        write(list.reborrow().get(i as u32), t);
                    }
                }
                {
                    let mut list = request.get().init_removed(removed.len() as u32);
                    for (i, id) in removed.iter().enumerate() {
                        list.set(i as u32, id);
                    }
                }
                if request.send().promise.await.is_err() {
                    return;
                }
            }
            current = now;
        }
    });
}

fn count(n: usize) -> String {
    if n == 1 { "1 item".into() } else { format!("{n} items") }
}

/// Into the trash, one by one (progress by items)
pub fn put(port: &mut Port, paths: &[PathBuf]) -> Result<(String, Vec<String>), String> {
    let total = paths.len() as u32;
    for (i, path) in paths.iter().enumerate() {
        if port.cancel.is_cancelled() {
            return Err("Cancelled".into());
        }
        port_progress(port, i as u32, total, path);
        trash::delete(path).map_err(|e| format!("“{}”: {e}", path.file_name().unwrap_or_default().to_string_lossy()))?;
    }
    Ok((format!("{} moved to the trash", count(paths.len())), Vec::new()))
}

fn port_progress(port: &mut Port, done: u32, total: u32, current: &Path) {
    port.progress_items(done, total, current);
}

fn items_of(ids: &[String]) -> Result<Vec<trash::TrashItem>, String> {
    let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    Ok(items.into_iter().filter(|i| wanted.contains(i.id.to_string_lossy().as_ref())).collect())
}

/// Back where they came from; the paths come back
pub fn restore(ids: &[String]) -> Result<(String, Vec<String>), String> {
    let items = items_of(ids)?;
    let paths: Vec<String> = items.iter().map(|i| i.original_path().to_string_lossy().into_owned()).collect();
    let n = items.len();
    trash::os_limited::restore_all(items).map_err(|e| match e {
        trash::Error::RestoreCollision { path, .. } => format!("“{}” exists already where it came from", path.display()),
        e => e.to_string(),
    })?;
    Ok((format!("{} restored", count(n)), paths))
}

/// Gone for good: these, or (ids None) everything
pub fn purge(ids: Option<&[String]>) -> Result<(String, Vec<String>), String> {
    let items = match ids {
        Some(ids) => items_of(ids)?,
        None => trash::os_limited::list().map_err(|e| e.to_string())?,
    };
    let n = items.len();
    trash::os_limited::purge_all(items).map_err(|e| e.to_string())?;
    Ok((format!("{} deleted", count(n)), Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_an_item() {
        assert_eq!(
            file_of(Path::new("/home/a/.local/share/Trash/info/x.txt.trashinfo")),
            Some(PathBuf::from("/home/a/.local/share/Trash/files/x.txt"))
        );
        assert_eq!(file_of(Path::new("/x/info/nothing")), None);
    }
}
