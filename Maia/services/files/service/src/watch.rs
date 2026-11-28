//! The content of a folder: the entries in batches, then the changes while the client watches;
//! and search by name.
//!
//! The disk is read on blocking threads; the listener is called from a local task (Cap'n Proto
//! objects are not Send), in order, one call after the other: a slow client slows only its own
//! folder. Changes come from inotify (the notify crate), gathered for DEBOUNCE.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};
use tokio::sync::mpsc;

use crate::Context;
use crate::entry::{self, EntryInfo};
use crate::files_capnp::directory_listener;
use crate::subscription::Cancel;

/// The first batch is small, so that the folder shows in the first frame; then larger ones
pub const FIRST_BATCH: usize = 100;
pub const BATCH: usize = 1000;
/// Changes are gathered this long: copying 500 files into the folder is a few messages
pub const DEBOUNCE: Duration = Duration::from_millis(40);
pub const SEARCH_LIMIT: usize = 5000;
pub const SEARCH_MAX_DEPTH: usize = 16;

enum Kind {
    Batch,
    Added,
    Changed,
}

async fn send_entries(listener: &directory_listener::Client, kind: Kind, entries: &[EntryInfo]) -> Result<(), capnp::Error> {
    macro_rules! send {
        ($request:expr) => {{
            let mut request = $request;
            let mut list = request.get().init_entries(entries.len() as u32);
            for (i, e) in entries.iter().enumerate() {
                entry::write(list.reborrow().get(i as u32), e);
            }
            request.send().promise.await?;
        }};
    }
    match kind {
        Kind::Batch => send!(listener.batch_request()),
        Kind::Added => send!(listener.added_request()),
        Kind::Changed => send!(listener.changed_request()),
    }
    Ok(())
}

async fn send_removed(listener: &directory_listener::Client, names: &[String]) -> Result<(), capnp::Error> {
    let mut request = listener.removed_request();
    let mut list = request.get().init_names(names.len() as u32);
    for (i, name) in names.iter().enumerate() {
        list.set(i as u32, name);
    }
    request.send().promise.await?;
    Ok(())
}

async fn send_done(listener: &directory_listener::Client, count: u32) -> Result<(), capnp::Error> {
    let mut request = listener.snapshot_done_request();
    request.get().set_count(count);
    request.send().promise.await?;
    Ok(())
}

async fn send_failed(listener: &directory_listener::Client, message: &str) {
    let mut request = listener.failed_request();
    request.get().set_message(message);
    let _ = request.send().promise.await;
}

// --- Watching a folder ---

pub fn watch_directory(path: PathBuf, listener: directory_listener::Client, context: Arc<Context>, cancel: Arc<Cancel>) {
    tokio::task::spawn_local(async move {
        if let Err(error) = run_watch(&path, &listener, &context, &cancel).await {
            // Mostly: the client went away
            if !cancel.is_cancelled() && error.kind != capnp::ErrorKind::Disconnected {
                eprintln!("maia-files-service: watching {}: {error}", path.display());
            }
        }
    });
}

async fn run_watch(path: &Path, listener: &directory_listener::Client, context: &Arc<Context>, cancel: &Arc<Cancel>) -> Result<(), capnp::Error> {
    if !path.is_dir() {
        send_failed(listener, &format!("“{}” does not exist or is not a folder", path.display())).await;
        return Ok(());
    }

    // Watched before the first list is read, so that nothing between is lost; what is reported
    // twice is sorted out with the names known
    let (event_tx, mut event_rx) = mpsc::unbounded_channel::<Vec<String>>();
    let watched = path.to_path_buf();
    let mut watcher = match notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        if let Ok(event) = result {
            let names: Vec<String> = event
                .paths
                .iter()
                .filter(|p| p.parent() == Some(watched.as_path()) || *p == &watched)
                .map(|p| if *p == watched { String::new() } else { p.file_name().unwrap_or_default().to_string_lossy().into_owned() })
                .collect();
            if !names.is_empty() {
                let _ = event_tx.send(names);
            }
        }
    }) {
        Ok(watcher) => Some(watcher),
        Err(error) => {
            eprintln!("maia-files-service: no inotify for {}: {error}", path.display());
            None
        }
    };
    if let Some(watcher) = watcher.as_mut() {
        let _ = watcher.watch(path, RecursiveMode::NonRecursive);
    }

    // --- The first list, in batches ---
    let (batch_tx, mut batch_rx) = mpsc::channel::<Result<Vec<EntryInfo>, String>>(4);
    {
        let (path, context, cancel) = (path.to_path_buf(), context.clone(), cancel.clone());
        tokio::task::spawn_blocking(move || {
            let reader = match fs::read_dir(&path) {
                Ok(reader) => reader,
                Err(error) => {
                    let _ = batch_tx.blocking_send(Err(format!("Cannot open “{}”: {error}", path.display())));
                    return;
                }
            };
            let writable = entry::writable(&path);
            let mut batch = Vec::with_capacity(FIRST_BATCH);
            let mut limit = FIRST_BATCH;
            for item in reader.flatten() {
                if cancel.is_cancelled() {
                    return;
                }
                let name = item.file_name().to_string_lossy().into_owned();
                if let Some(info) = entry::stat(&path, &name, writable, &context.special, &context.mime) {
                    batch.push(info);
                }
                if batch.len() >= limit {
                    if batch_tx.blocking_send(Ok(std::mem::take(&mut batch))).is_err() {
                        return;
                    }
                    limit = BATCH;
                }
            }
            if !batch.is_empty() {
                let _ = batch_tx.blocking_send(Ok(batch));
            }
        });
    }

    let mut known: HashSet<String> = HashSet::new();
    while let Some(message) = batch_rx.recv().await {
        if cancel.is_cancelled() {
            return Ok(());
        }
        match message {
            Ok(batch) => {
                known.extend(batch.iter().map(|e| e.name.clone()));
                send_entries(listener, Kind::Batch, &batch).await?;
            }
            Err(message) => {
                send_failed(listener, &message).await;
                return Ok(());
            }
        }
    }
    if cancel.is_cancelled() {
        return Ok(());
    }
    send_done(listener, known.len() as u32).await?;

    // --- The changes ---
    loop {
        let mut pending: HashSet<String> = tokio::select! {
            _ = cancel.cancelled() => return Ok(()),
            names = event_rx.recv() => match names {
                Some(names) => names.into_iter().collect(),
                None => return Ok(()),
            },
        };
        let deadline = tokio::time::sleep(DEBOUNCE);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                _ = &mut deadline => break,
                more = event_rx.recv() => match more {
                    Some(names) => pending.extend(names),
                    None => break,
                },
            }
        }

        // An empty name: the folder itself (removed, renamed)
        if pending.remove("") && !path.is_dir() {
            send_failed(listener, "The folder was removed").await;
            return Ok(());
        }
        let (dir, context2) = (path.to_path_buf(), context.clone());
        let names: Vec<String> = pending.into_iter().collect();
        let stats = tokio::task::spawn_blocking(move || {
            let writable = entry::writable(&dir);
            names.into_iter().map(|name| {
                let info = entry::stat(&dir, &name, writable, &context2.special, &context2.mime);
                (name, info)
            }).collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        let (mut added, mut changed, mut removed) = (Vec::new(), Vec::new(), Vec::new());
        for (name, info) in stats {
            match info {
                Some(info) => {
                    if known.insert(name) {
                        added.push(info)
                    } else {
                        changed.push(info)
                    }
                }
                None => {
                    if known.remove(&name) {
                        removed.push(name);
                    }
                }
            }
        }
        if !removed.is_empty() {
            send_removed(listener, &removed).await?;
        }
        if !added.is_empty() {
            send_entries(listener, Kind::Added, &added).await?;
        }
        if !changed.is_empty() {
            send_entries(listener, Kind::Changed, &changed).await?;
        }
    }
}

// --- Search ---

pub fn search(path: PathBuf, query: String, listener: directory_listener::Client, context: Arc<Context>, cancel: Arc<Cancel>) {
    tokio::task::spawn_local(async move {
        let (tx, mut rx) = mpsc::channel::<Vec<EntryInfo>>(4);
        {
            let cancel = cancel.clone();
            let needle = query.to_lowercase();
            tokio::task::spawn_blocking(move || {
                let mut batch = Vec::new();
                let mut found = 0usize;
                let mut last_send = Instant::now();
                let mut stack = vec![(path, 0usize)];
                while let Some((dir, depth)) = stack.pop() {
                    let Ok(reader) = fs::read_dir(&dir) else { continue };
                    let writable = entry::writable(&dir);
                    for item in reader.flatten() {
                        if cancel.is_cancelled() || found >= SEARCH_LIMIT {
                            return;
                        }
                        let name = item.file_name().to_string_lossy().into_owned();
                        let Ok(file_type) = item.file_type() else { continue };
                        // Hidden folders and links are not entered (speed, loops of links)
                        if file_type.is_dir() && !name.starts_with('.') && depth < SEARCH_MAX_DEPTH {
                            stack.push((item.path(), depth + 1));
                        }
                        if name.to_lowercase().contains(&needle) {
                            if let Some(info) = entry::stat(&dir, &name, writable, &context.special, &context.mime) {
                                batch.push(info);
                                found += 1;
                            }
                        }
                    }
                    // Results in batches: every 200 or every 100 ms
                    if !batch.is_empty() && (batch.len() >= 200 || last_send.elapsed() > Duration::from_millis(100)) {
                        if tx.blocking_send(std::mem::take(&mut batch)).is_err() {
                            return;
                        }
                        last_send = Instant::now();
                    }
                }
                if !batch.is_empty() {
                    let _ = tx.blocking_send(batch);
                }
            });
        }
        let mut count = 0u32;
        while let Some(batch) = rx.recv().await {
            if cancel.is_cancelled() {
                return;
            }
            count += batch.len() as u32;
            if send_entries(&listener, Kind::Batch, &batch).await.is_err() {
                return;
            }
        }
        if !cancel.is_cancelled() {
            let _ = send_done(&listener, count).await;
        }
    });
}
