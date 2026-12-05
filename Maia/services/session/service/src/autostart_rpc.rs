//! The Cap'n Proto side of the autostart (contract ../contract/autostart.capnp), on its own socket.
//!
//! `AutostartHub` holds the entries and who listens. The directories are followed with inotify
//! (no polling): a moment after a change (an installation writes several files) they are read
//! again on a blocking thread, and the listeners get the list when it changed. A change through
//! the contract is written on a blocking thread, one at a time, and the list read again at once.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use notify::{RecursiveMode, Watcher};
use tokio::sync::mpsc;
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::autostart::{self, Change, Dirs, Entry, Origin, Refusal};
use crate::autostart_capnp::{self as a, autostart as service, entries_listener, subscription};

/// Changes of the directories are gathered for this long
const SETTLE: Duration = Duration::from_millis(200);

fn log(message: impl AsRef<str>) {
    eprintln!("maia-session-service: autostart: {}", message.as_ref());
}

pub struct AutostartHub {
    dirs: Dirs,
    /// The file names (without .desktop) Maia starts itself (session.toml)
    parts: Vec<String>,
    entries: RefCell<Vec<Entry>>,
    listeners: RefCell<Vec<(u64, entries_listener::Client)>>,
    next_listener: Cell<u64>,
    /// One change at a time: each starts from the files the one before wrote
    changes: tokio::sync::Mutex<()>,
    /// The inotify watch and the directories it follows (kept while the hub lives)
    watcher: RefCell<Option<notify::RecommendedWatcher>>,
    watched: RefCell<HashSet<PathBuf>>,
}

pub type AutostartHubRef = Rc<AutostartHub>;

impl AutostartHub {
    /// Reads the entries (on a blocking thread)
    pub async fn new(dirs: Dirs, parts: Vec<String>) -> AutostartHubRef {
        let entries = {
            let (dirs, parts) = (dirs.clone(), parts.clone());
            tokio::task::spawn_blocking(move || autostart::scan(&dirs, &parts)).await.unwrap_or_default()
        };
        Rc::new(AutostartHub {
            dirs,
            parts,
            entries: RefCell::new(entries),
            listeners: RefCell::new(Vec::new()),
            next_listener: Cell::new(1),
            changes: tokio::sync::Mutex::new(()),
            watcher: RefCell::new(None),
            watched: RefCell::new(HashSet::new()),
        })
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.borrow().clone()
    }

    /// Follows the directories: the user's and the system's, a missing one through its parent
    /// (made later: the user's first own entry)
    pub fn watch(hub: &AutostartHubRef) {
        let (tx, mut rx) = mpsc::unbounded_channel::<()>();
        let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok() {
                let _ = tx.send(());
            }
        });
        match watcher {
            Ok(watcher) => *hub.watcher.borrow_mut() = Some(watcher),
            Err(error) => {
                log(format!("no inotify, changes of the entries are not seen: {error}"));
                return;
            }
        }
        hub.follow_directories();
        let weak = Rc::downgrade(hub);
        tokio::task::spawn_local(async move {
            while rx.recv().await.is_some() {
                tokio::time::sleep(SETTLE).await;
                while rx.try_recv().is_ok() {}
                let Some(hub) = weak.upgrade() else { return };
                hub.follow_directories();
                AutostartHub::read_again(&hub).await;
            }
        });
    }

    fn follow_directories(&self) {
        let mut watcher = self.watcher.borrow_mut();
        let Some(watcher) = watcher.as_mut() else { return };
        let mut watched = self.watched.borrow_mut();
        for dir in self.dirs.all() {
            let target = if dir.is_dir() { dir.clone() } else { dir.parent().map(PathBuf::from).unwrap_or(dir.clone()) };
            if target.is_dir() && !watched.contains(&target) && watcher.watch(&target, RecursiveMode::NonRecursive).is_ok() {
                watched.insert(target);
            }
        }
    }

    /// The entries read again; the listeners told when they changed
    async fn read_again(hub: &AutostartHubRef) {
        let (dirs, parts) = (hub.dirs.clone(), hub.parts.clone());
        let Ok(entries) = tokio::task::spawn_blocking(move || autostart::scan(&dirs, &parts)).await else { return };
        if *hub.entries.borrow() == entries {
            return;
        }
        *hub.entries.borrow_mut() = entries;
        AutostartHub::tell_all(hub);
    }

    fn request(&self, listener: &entries_listener::Client) -> capnp::capability::Request<entries_listener::entries_params::Owned, entries_listener::entries_results::Owned> {
        let entries = self.entries.borrow();
        let mut request = listener.entries_request();
        let mut list = request.get().init_entries(entries.len() as u32);
        for (i, entry) in entries.iter().enumerate() {
            write_entry(list.reborrow().get(i as u32), entry);
        }
        request
    }

    fn tell_all(hub: &AutostartHubRef) {
        let listeners: Vec<(u64, entries_listener::Client)> = hub.listeners.borrow().clone();
        for (id, listener) in listeners {
            let request = hub.request(&listener);
            let weak = Rc::downgrade(hub);
            tokio::task::spawn_local(async move {
                // A listener that is gone goes from the list
                if request.send().promise.await.is_err() {
                    if let Some(hub) = weak.upgrade() {
                        hub.listeners.borrow_mut().retain(|(i, _)| *i != id);
                    }
                }
            });
        }
    }

    fn add_listener(hub: &AutostartHubRef, listener: entries_listener::Client) -> u64 {
        let id = hub.next_listener.get();
        hub.next_listener.set(id + 1);
        hub.listeners.borrow_mut().push((id, listener.clone()));
        let request = hub.request(&listener);
        tokio::task::spawn_local(async move {
            let _ = request.send().promise.await;
        });
        id
    }

    /// A change written on a blocking thread, one at a time; the list read again right after
    async fn change<T: Send + 'static>(
        hub: &AutostartHubRef,
        write: impl FnOnce(&Dirs, &[Entry]) -> Change<T> + Send + 'static,
    ) -> Change<T> {
        let _turn = hub.changes.lock().await;
        let (dirs, entries) = (hub.dirs.clone(), hub.entries());
        let outcome = tokio::task::spawn_blocking(move || write(&dirs, &entries))
            .await
            .unwrap_or_else(|e| Err((Refusal::Failed, e.to_string())));
        AutostartHub::read_again(hub).await;
        outcome
    }
}

fn write_entry(mut b: a::entry::Builder, entry: &Entry) {
    b.set_id(&entry.id);
    b.set_name(&entry.name);
    b.set_comment(&entry.comment);
    b.set_icon(&entry.icon);
    b.set_command(&entry.exec);
    b.set_origin(match entry.origin {
        Origin::System => a::Origin::System,
        Origin::User => a::Origin::User,
        Origin::Changed => a::Origin::Changed,
    });
    b.set_enabled(entry.enabled);
    b.set_applies_here(entry.applies_here);
    b.set_part_of_session(entry.part_of_session);
    b.set_background(entry.background);
}

fn write_result<T>(mut b: a::result::Builder, outcome: &Change<T>) {
    match outcome {
        Ok(_) => b.set_error(a::ErrorCode::None),
        Err((refusal, message)) => {
            b.set_error(match refusal {
                Refusal::NotFound => a::ErrorCode::NotFound,
                Refusal::NotAllowed => a::ErrorCode::NotAllowed,
                Refusal::Failed => a::ErrorCode::Failed,
            });
            b.set_message(message);
        }
    }
}

fn text(reader: capnp::Result<capnp::text::Reader>) -> capnp::Result<String> {
    Ok(reader?.to_string()?)
}

/// A watch of the entries; its end (dropped, the client gone) removes the listener
struct SubscriptionImpl {
    hub: Weak<AutostartHub>,
    id: u64,
}

impl Drop for SubscriptionImpl {
    fn drop(&mut self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.listeners.borrow_mut().retain(|(i, _)| *i != self.id);
        }
    }
}

impl subscription::Server for SubscriptionImpl {}

pub struct AutostartService {
    hub: AutostartHubRef,
}

impl AutostartService {
    pub fn client(hub: AutostartHubRef) -> service::Client {
        capnp_rpc::new_client(AutostartService { hub })
    }
}

impl service::Server for AutostartService {
    async fn watch(self: Rc<Self>, params: service::WatchParams, mut results: service::WatchResults) -> Result<(), capnp::Error> {
        let id = AutostartHub::add_listener(&self.hub, params.get()?.get_listener()?);
        results.get().set_subscription(capnp_rpc::new_client(SubscriptionImpl { hub: Rc::downgrade(&self.hub), id }));
        Ok(())
    }

    async fn set_enabled(self: Rc<Self>, params: service::SetEnabledParams, mut results: service::SetEnabledResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (id, enabled) = (text(params.get_id())?, params.get_enabled());
        let outcome = AutostartHub::change(&self.hub, move |dirs, entries| autostart::set_enabled(dirs, entries, &id, enabled)).await;
        if let Err((_, message)) = &outcome {
            log(format!("not changed: {message}"));
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn add_application(
        self: Rc<Self>,
        params: service::AddApplicationParams,
        mut results: service::AddApplicationResults,
    ) -> Result<(), capnp::Error> {
        let application = text(params.get()?.get_application())?;
        let outcome = AutostartHub::change(&self.hub, move |dirs, entries| autostart::add_application(dirs, entries, &application)).await;
        if let Err((_, message)) = &outcome {
            log(format!("not added: {message}"));
        }
        let mut r = results.get();
        r.set_id(outcome.as_deref().unwrap_or(""));
        write_result(r.init_result(), &outcome);
        Ok(())
    }

    async fn remove(self: Rc<Self>, params: service::RemoveParams, mut results: service::RemoveResults) -> Result<(), capnp::Error> {
        let id = text(params.get()?.get_id())?;
        let outcome = AutostartHub::change(&self.hub, move |dirs, entries| autostart::remove(dirs, entries, &id)).await;
        if let Err((_, message)) = &outcome {
            log(format!("not removed: {message}"));
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }
}

/// Serves one client connection in the background
pub fn serve(stream: tokio::net::UnixStream, service: service::Client) {
    let (reader, writer) = stream.compat().split();
    let network = twoparty::VatNetwork::new(
        futures::io::BufReader::new(reader),
        futures::io::BufWriter::new(writer),
        rpc_twoparty_capnp::Side::Server,
        Default::default(),
    );
    let rpc_system = RpcSystem::new(Box::new(network), Some(service.client));
    tokio::task::spawn_local(async move {
        let _ = rpc_system.await;
    });
}
