//! Operations on files: a new folder, a new name, and the jobs: copy and move (with what to do when
//! a name exists already), into the trash, out of it, and emptying it.
//!
//! A job works on a blocking thread and talks to its client through a local task (Cap'n Proto
//! objects are not Send): progress at most every PROGRESS_INTERVAL, a conflict asked and waited
//! for, the end with what was created. Dropping the job's handle cancels it between two steps (a
//! file being copied is removed again).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, oneshot};

use crate::Context;
use crate::entry::{self, EntryInfo};
use crate::files_capnp::{ConflictChoice, ConflictPolicy, job_listener};
use crate::subscription::Cancel;

pub const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const BUFFER: usize = 1 << 20;

/// A name that is free in `parent`: "New folder", "New folder (2)"… A file keeps its extension
/// last: "photo (2).jpg"; "archive.tar.gz" becomes "archive (2).tar.gz".
pub fn unique_name(parent: &Path, base: &str) -> String {
    if fs::symlink_metadata(parent.join(base)).is_err() {
        return base.to_string();
    }
    let split = match base.strip_prefix('.') {
        Some(rest) => rest.find('.').map(|i| i + 1),
        None => base.find('.'),
    };
    let (stem, extension) = match split {
        Some(dot) if dot > 0 => (&base[..dot], &base[dot..]),
        _ => (base, ""),
    };
    (2..).map(|i| format!("{stem} ({i}){extension}")).find(|c| fs::symlink_metadata(parent.join(c)).is_err()).unwrap()
}

/// A name a folder can hold
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.contains('\0') && name != "." && name != ".."
}

pub fn create_folder(parent: &Path, base: &str) -> Result<String, String> {
    let base = base.trim();
    if !valid_name(base) {
        return Err("This name cannot be used".into());
    }
    let name = unique_name(parent, base);
    fs::create_dir(parent.join(&name)).map_err(|e| message(&parent.join(&name), &e))?;
    Ok(name)
}

pub fn rename(parent: &Path, old_name: &str, new_name: &str) -> Result<(), String> {
    let new_name = new_name.trim();
    if !valid_name(new_name) || !valid_name(old_name) {
        return Err("This name cannot be used".into());
    }
    if new_name == old_name {
        return Ok(());
    }
    // A change of case only is allowed (on case-insensitive drives the names are one)
    if fs::symlink_metadata(parent.join(new_name)).is_ok() && new_name.to_lowercase() != old_name.to_lowercase() {
        return Err(format!("“{new_name}” already exists in this folder"));
    }
    fs::rename(parent.join(old_name), parent.join(new_name)).map_err(|e| message(&parent.join(old_name), &e))
}

/// An error for people: the file's name and what the system said
fn message(path: &Path, error: &std::io::Error) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
    let what = match error.kind() {
        std::io::ErrorKind::PermissionDenied => "you may not change it".to_string(),
        std::io::ErrorKind::NotFound => "it is not there any more".to_string(),
        std::io::ErrorKind::StorageFull => "the drive is full".to_string(),
        std::io::ErrorKind::ReadOnlyFilesystem => "the drive is read-only".to_string(),
        _ => error.to_string(),
    };
    format!("“{name}”: {what}")
}

// --- Jobs ---

enum Event {
    Progress { done_bytes: u64, total_bytes: u64, done_items: u32, total_items: u32, current: String },
    Conflict { source: Box<EntryInfo>, existing: Box<EntryInfo>, answer: oneshot::Sender<(ConflictChoice, bool)> },
    Finished { ok: bool, message: String, created: Vec<String> },
}

/// What the work of a job uses: its progress, its questions, its cancellation
pub struct Port {
    tx: mpsc::Sender<Event>,
    pub cancel: Arc<Cancel>,
    last_progress: Option<Instant>,
}

impl Port {
    fn progress(&mut self, done_bytes: u64, total_bytes: u64, done_items: u32, total_items: u32, current: &Path, force: bool) {
        if !force && self.last_progress.is_some_and(|t| t.elapsed() < PROGRESS_INTERVAL) {
            return;
        }
        self.last_progress = Some(Instant::now());
        let current = current.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let _ = self.tx.blocking_send(Event::Progress { done_bytes, total_bytes, done_items, total_items, current });
    }

    /// Progress by items only (the trash)
    pub fn progress_items(&mut self, done: u32, total: u32, current: &Path) {
        self.progress(0, 0, done, total, current, true);
    }

    /// Asks the client and waits for it; a client that is gone cancels
    fn conflict(&self, source: EntryInfo, existing: EntryInfo) -> (ConflictChoice, bool) {
        let (answer, receive) = oneshot::channel();
        if self.tx.blocking_send(Event::Conflict { source: Box::new(source), existing: Box::new(existing), answer }).is_err() {
            return (ConflictChoice::Cancel, true);
        }
        receive.blocking_recv().unwrap_or((ConflictChoice::Cancel, true))
    }

    fn cancelled(&self) -> Result<(), String> {
        if self.cancel.is_cancelled() { Err("Cancelled".into()) } else { Ok(()) }
    }
}

/// The result of a job's work: a message, and the paths it created
type Outcome = Result<(String, Vec<String>), String>;

/// Runs `work` on a blocking thread, its events to `listener`
pub fn run_job<F>(listener: job_listener::Client, cancel: Arc<Cancel>, work: F)
where
    F: FnOnce(&mut Port) -> Outcome + Send + 'static,
{
    let (tx, mut rx) = mpsc::channel::<Event>(16);
    {
        let cancel = cancel.clone();
        tokio::task::spawn_blocking(move || {
            let mut port = Port { tx: tx.clone(), cancel, last_progress: None };
            let event = match work(&mut port) {
                Ok((message, created)) => Event::Finished { ok: true, message, created },
                Err(message) => Event::Finished { ok: false, message, created: Vec::new() },
            };
            let _ = tx.blocking_send(event);
        });
    }
    tokio::task::spawn_local(async move {
        while let Some(event) = rx.recv().await {
            match event {
                Event::Progress { done_bytes, total_bytes, done_items, total_items, current } => {
                    let mut request = listener.progress_request();
                    let mut p = request.get();
                    p.set_done_bytes(done_bytes);
                    p.set_total_bytes(total_bytes);
                    p.set_done_items(done_items);
                    p.set_total_items(total_items);
                    p.set_current(&current);
                    // A client that is gone: the work stops at its next step
                    if request.send().promise.await.is_err() {
                        cancel.cancel();
                    }
                }
                Event::Conflict { source, existing, answer } => {
                    let mut request = listener.conflict_request();
                    entry::write(request.get().init_source(), &source);
                    entry::write(request.get().init_existing(), &existing);
                    let choice = match request.send().promise.await {
                        Ok(reply) => match reply.get() {
                            Ok(r) => (r.get_choice().unwrap_or(ConflictChoice::Cancel), r.get_for_all()),
                            Err(_) => (ConflictChoice::Cancel, true),
                        },
                        Err(_) => (ConflictChoice::Cancel, true),
                    };
                    let _ = answer.send(choice);
                }
                Event::Finished { ok, message, created } => {
                    let mut request = listener.finished_request();
                    {
                        let mut result = request.get().init_result();
                        result.set_ok(ok);
                        result.set_message(&message);
                    }
                    let mut list = request.get().init_created(created.len() as u32);
                    for (i, path) in created.iter().enumerate() {
                        list.set(i as u32, path);
                    }
                    let _ = request.send().promise.await;
                    return;
                }
            }
        }
    });
}

// --- Copy and move ---

/// Items and bytes below `path` (folders entered, links as links)
fn measure(path: &Path, items: &mut u32, bytes: &mut u64) {
    let Ok(meta) = fs::symlink_metadata(path) else { return };
    *items += 1;
    if meta.is_dir() {
        if let Ok(reader) = fs::read_dir(path) {
            for item in reader.flatten() {
                measure(&item.path(), items, bytes);
            }
        }
    } else if meta.is_file() {
        *bytes += meta.len();
    }
}

/// What to do with names that exist: the policy, or what the user chose "for all"
struct Conflicts {
    policy: ConflictPolicy,
}

enum Decision {
    Write(PathBuf),
    /// A folder onto a folder: its content goes into the one there
    Merge(PathBuf),
    Skip,
}

struct Transfer<'a> {
    port: &'a mut Port,
    context: &'a Context,
    conflicts: Conflicts,
    total_bytes: u64,
    total_items: u32,
    done_bytes: u64,
    done_items: u32,
}

impl Transfer<'_> {
    fn progress(&mut self, current: &Path, force: bool) {
        let (db, tb, di, ti) = (self.done_bytes, self.total_bytes, self.done_items, self.total_items);
        self.port.progress(db, tb, di, ti, current, force);
    }

    /// Where `source` goes in `folder`, when its name exists there already
    fn decide(&mut self, source: &Path, folder: &Path, name: &str) -> Result<Decision, String> {
        let target = folder.join(name);
        let Ok(existing_meta) = fs::symlink_metadata(&target) else { return Ok(Decision::Write(target)) };
        // A copy into its own folder: a second one beside it, never a "replace" of itself
        if fs::canonicalize(&target).ok() == fs::canonicalize(source).ok() {
            return Ok(Decision::Write(folder.join(unique_name(folder, name))));
        }
        let choice = match self.conflicts.policy {
            ConflictPolicy::Replace => ConflictChoice::Replace,
            ConflictPolicy::Skip => ConflictChoice::Skip,
            ConflictPolicy::KeepBoth => ConflictChoice::KeepBoth,
            ConflictPolicy::Ask => {
                let (Some(source_entry), Some(existing)) = (
                    entry::stat_path(source, &self.context.special, &self.context.mime),
                    entry::stat_path(&target, &self.context.special, &self.context.mime),
                ) else {
                    return Ok(Decision::Write(target));
                };
                let (choice, for_all) = self.port.conflict(source_entry, existing);
                if for_all {
                    self.conflicts.policy = match choice {
                        ConflictChoice::Replace => ConflictPolicy::Replace,
                        ConflictChoice::Skip => ConflictPolicy::Skip,
                        ConflictChoice::KeepBoth => ConflictPolicy::KeepBoth,
                        ConflictChoice::Cancel => ConflictPolicy::Ask,
                    };
                }
                choice
            }
        };
        let source_is_dir = fs::symlink_metadata(source).map(|m| m.is_dir()).unwrap_or(false);
        match choice {
            ConflictChoice::Cancel => Err("Cancelled".into()),
            ConflictChoice::Skip => Ok(Decision::Skip),
            ConflictChoice::KeepBoth => Ok(Decision::Write(folder.join(unique_name(folder, name)))),
            ConflictChoice::Replace if source_is_dir && existing_meta.is_dir() => Ok(Decision::Merge(target)),
            ConflictChoice::Replace => {
                let removed = if existing_meta.is_dir() { fs::remove_dir_all(&target) } else { fs::remove_file(&target) };
                removed.map_err(|e| message(&target, &e))?;
                Ok(Decision::Write(target))
            }
        }
    }

    /// Copies `source` to `target`, which is free (or a folder to merge into)
    fn copy(&mut self, source: &Path, target: &Path, merge: bool) -> Result<(), String> {
        self.port.cancelled()?;
        let meta = fs::symlink_metadata(source).map_err(|e| message(source, &e))?;
        if meta.file_type().is_symlink() {
            let link = fs::read_link(source).map_err(|e| message(source, &e))?;
            std::os::unix::fs::symlink(link, target).map_err(|e| message(target, &e))?;
        } else if meta.is_dir() {
            if !merge {
                fs::create_dir(target).map_err(|e| message(target, &e))?;
            }
            for item in fs::read_dir(source).map_err(|e| message(source, &e))?.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                let child = item.path();
                match if merge { self.decide(&child, target, &name)? } else { Decision::Write(target.join(&name)) } {
                    Decision::Write(to) => self.copy(&child, &to, false)?,
                    Decision::Merge(to) => self.copy(&child, &to, true)?,
                    Decision::Skip => self.skip(&child),
                }
            }
            let _ = fs::set_permissions(target, meta.permissions());
            let _ = filetime::set_file_mtime(target, filetime::FileTime::from_last_modification_time(&meta));
        } else {
            self.copy_file(source, target, &meta)?;
        }
        self.done_items += 1;
        self.progress(source, false);
        Ok(())
    }

    fn copy_file(&mut self, source: &Path, target: &Path, meta: &fs::Metadata) -> Result<(), String> {
        let mut input = fs::File::open(source).map_err(|e| message(source, &e))?;
        let mut output = fs::File::create(target).map_err(|e| message(target, &e))?;
        let mut buffer = vec![0u8; BUFFER];
        let result = (|| {
            loop {
                self.port.cancelled()?;
                let read = input.read(&mut buffer).map_err(|e| message(source, &e))?;
                if read == 0 {
                    return Ok(());
                }
                output.write_all(&buffer[..read]).map_err(|e| message(target, &e))?;
                self.done_bytes += read as u64;
                self.progress(source, false);
            }
        })();
        drop(output);
        if result.is_err() {
            // Half a file is worse than none
            let _ = fs::remove_file(target);
            return result;
        }
        let _ = fs::set_permissions(target, meta.permissions());
        let _ = filetime::set_file_mtime(target, filetime::FileTime::from_last_modification_time(meta));
        Ok(())
    }

    /// Counts a skipped item as done
    fn skip(&mut self, source: &Path) {
        let (mut items, mut bytes) = (0, 0);
        measure(source, &mut items, &mut bytes);
        self.done_items += items;
        self.done_bytes += bytes;
    }
}

fn remove(path: &Path) -> std::io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}

/// Copies or moves `sources` into `destination`; the paths created come back
pub fn transfer(port: &mut Port, context: &Context, sources: &[PathBuf], destination: &Path, is_move: bool, policy: ConflictPolicy) -> Outcome {
    if !destination.is_dir() {
        return Err(format!("“{}” is not a folder", destination.display()));
    }
    let (mut total_items, mut total_bytes) = (0, 0);
    for source in sources {
        measure(source, &mut total_items, &mut total_bytes);
    }
    let mut job = Transfer { port, context, conflicts: Conflicts { policy }, total_bytes, total_items, done_bytes: 0, done_items: 0 };
    let mut created = Vec::new();
    for source in sources {
        let Some(name) = source.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        if destination.starts_with(source) {
            return Err(format!("“{name}” cannot go into itself"));
        }
        // Moved where it is already: nothing to do
        if is_move && source.parent() == Some(destination) {
            job.skip(source);
            continue;
        }
        job.progress(source, true);
        let target = match job.decide(source, destination, &name)? {
            Decision::Skip => {
                job.skip(source);
                continue;
            }
            Decision::Write(target) => {
                // On one drive a move is a new name: instant, whatever its size
                if is_move && fs::rename(source, &target).is_ok() {
                    job.skip(&target);
                    created.push(target.to_string_lossy().into_owned());
                    continue;
                }
                job.copy(source, &target, false)?;
                target
            }
            Decision::Merge(target) => {
                job.copy(source, &target, true)?;
                target
            }
        };
        if is_move {
            remove(source).map_err(|e| message(source, &e))?;
        }
        created.push(target.to_string_lossy().into_owned());
    }
    job.progress(destination, true);
    let count = sources.len();
    let what = if count == 1 { "1 item".to_string() } else { format!("{count} items") };
    Ok((format!("{what} {}", if is_move { "moved" } else { "copied" }), created))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_names() {
        let dir = std::env::temp_dir().join(format!("maia-files-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for name in ["New folder", "photo.jpg", "archive.tar.gz", ".bashrc"] {
            fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(unique_name(&dir, "free"), "free");
        assert_eq!(unique_name(&dir, "New folder"), "New folder (2)");
        assert_eq!(unique_name(&dir, "photo.jpg"), "photo (2).jpg");
        assert_eq!(unique_name(&dir, "archive.tar.gz"), "archive (2).tar.gz");
        assert_eq!(unique_name(&dir, ".bashrc"), ".bashrc (2)");
        fs::write(dir.join("photo (2).jpg"), "").unwrap();
        assert_eq!(unique_name(&dir, "photo.jpg"), "photo (3).jpg");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn new_folders_and_names() {
        let dir = std::env::temp_dir().join(format!("maia-files-rename-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(create_folder(&dir, "New folder").unwrap(), "New folder");
        assert_eq!(create_folder(&dir, "New folder").unwrap(), "New folder (2)");
        assert!(create_folder(&dir, "a/b").is_err());
        fs::write(dir.join("a.txt"), "").unwrap();
        fs::write(dir.join("b.txt"), "").unwrap();
        assert!(rename(&dir, "a.txt", "b.txt").unwrap_err().contains("already exists"));
        assert!(rename(&dir, "a.txt", "..").is_err());
        rename(&dir, "a.txt", "A.txt").unwrap();
        assert!(dir.join("A.txt").exists());
        assert!(rename(&dir, "gone.txt", "x.txt").unwrap_err().contains("not there"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
