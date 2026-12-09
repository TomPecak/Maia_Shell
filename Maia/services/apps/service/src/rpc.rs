//! The Cap'n Proto side of the service (contract ../contract/apps.capnp): AppService, the bootstrap
//! capability of the service's socket, and the Hub that keeps the index, the favourites, the
//! pinned applications and the listeners.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use maia_mime::MimeDb;
use notify::{RecursiveMode, Watcher};
use tokio::sync::mpsc;
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::apps_capnp::{app, app_service, apps_listener, favorites_listener, pin_list, pins_listener, result, subscription};
use crate::desktop::DesktopEntry;
use crate::favorites;
use crate::index::{self, Dirs, Index};
use crate::launch;
use crate::mimeapps;
use crate::pins;
use crate::settings::{self, Settings};
use crate::starter::Starter;
use crate::terminals;

/// Changes of the directories are gathered for this long (an installation writes many files)
const SETTLE: Duration = Duration::from_millis(300);

fn text(reader: capnp::Result<capnp::text::Reader>) -> capnp::Result<String> {
    Ok(reader?.to_string()?)
}

fn texts(reader: capnp::Result<capnp::text_list::Reader>) -> capnp::Result<Vec<String>> {
    reader?.iter().map(|t| Ok(t?.to_string()?)).collect()
}

fn set_texts(mut list: capnp::text_list::Builder, values: &[String]) {
    for (i, v) in values.iter().enumerate() {
        list.set(i as u32, v);
    }
}

fn write_app(mut b: app::Builder, a: &DesktopEntry) {
    b.set_id(&a.id);
    b.set_name(&a.name);
    b.set_generic_name(&a.generic_name);
    b.set_comment(&a.comment);
    b.set_icon(&a.icon);
    set_texts(b.reborrow().init_categories(a.categories.len() as u32), &a.categories);
    set_texts(b.reborrow().init_keywords(a.keywords.len() as u32), &a.keywords);
    set_texts(b.reborrow().init_mime_types(a.mime_types.len() as u32), &a.mime_types);
    b.set_terminal(a.terminal);
    b.set_no_display(a.no_display);
    b.set_takes_files(a.takes_files());
}

fn write_result(mut b: result::Builder, outcome: &Result<(), String>) {
    match outcome {
        Ok(()) => b.set_ok(true),
        Err(message) => {
            b.set_ok(false);
            b.set_message(message);
        }
    }
}

/// The index, the type database, the favourites, the pinned applications and the listeners; on
/// the event loop's thread
pub struct Hub {
    dirs: Dirs,
    mime: Arc<MimeDb>,
    index: RefCell<Arc<Index>>,
    listeners: RefCell<Vec<(u64, apps_listener::Client)>>,
    // The service's settings (the favourites, the pinned applications) and their file
    settings: RefCell<Settings>,
    settings_file: PathBuf,
    // One change of the settings at a time: each starts from what the one before saved, and the
    // file is written whole (a change of the favourites never loses one of the pinned, and back)
    settings_changes: tokio::sync::Mutex<()>,
    favorites_listeners: RefCell<Vec<(u64, favorites_listener::Client)>>,
    // (id, the list's key, listener)
    pins_listeners: RefCell<Vec<(u64, pins::ListName, pins_listener::Client)>>,
    next_listener: Cell<u64>,
}

impl Hub {
    /// `settings`: read from `settings_file` at the start (settings.rs)
    pub fn new(dirs: Dirs, mime: Arc<MimeDb>, index: Index, settings: Settings, settings_file: PathBuf) -> Rc<Hub> {
        Rc::new(Hub {
            dirs,
            mime,
            index: RefCell::new(Arc::new(index)),
            listeners: RefCell::new(Vec::new()),
            settings: RefCell::new(settings),
            settings_file,
            settings_changes: tokio::sync::Mutex::new(()),
            favorites_listeners: RefCell::new(Vec::new()),
            pins_listeners: RefCell::new(Vec::new()),
            next_listener: Cell::new(1),
        })
    }

    pub fn index(&self) -> Arc<Index> {
        self.index.borrow().clone()
    }

    /// Follows the desktop entries and the mimeapps.list files: the index is read again a moment
    /// after they change, and the listeners hear the applications when they changed
    pub fn watch(hub: &Rc<Hub>) {
        let (tx, mut rx) = mpsc::unbounded_channel::<()>();
        let mut watcher = match notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if event.is_ok() {
                let _ = tx.send(());
            }
        }) {
            Ok(watcher) => watcher,
            Err(error) => {
                eprintln!("maia-apps-service: no inotify, applications installed later are not seen: {error}");
                return;
            }
        };
        let dirs = &hub.dirs;
        for data in &dirs.data {
            let applications = data.join("applications");
            if applications.is_dir() {
                let _ = watcher.watch(&applications, RecursiveMode::Recursive);
            } else if data.is_dir() {
                // applications/ made later (the user's first own entry)
                let _ = watcher.watch(data, RecursiveMode::NonRecursive);
            }
        }
        let mut config: Vec<PathBuf> = vec![dirs.config_home.clone()];
        config.extend(dirs.config_dirs.iter().cloned());
        for dir in config.iter().filter(|d| d.is_dir()) {
            let _ = watcher.watch(dir, RecursiveMode::NonRecursive);
        }
        let weak = Rc::downgrade(hub);
        tokio::task::spawn_local(async move {
            let _watcher = watcher;
            while rx.recv().await.is_some() {
                tokio::time::sleep(SETTLE).await;
                while rx.try_recv().is_ok() {}
                let Some(hub) = weak.upgrade() else { return };
                let dirs = hub.dirs.clone();
                drop(hub);
                let Ok(index) = tokio::task::spawn_blocking(move || index::scan(&dirs)).await else { continue };
                let Some(hub) = weak.upgrade() else { return };
                let changed = hub.index.borrow().apps != index.apps;
                *hub.index.borrow_mut() = Arc::new(index);
                if changed {
                    Hub::tell_all(&hub);
                }
            }
        });
    }

    fn apps_request(&self, listener: &apps_listener::Client) -> capnp::capability::Request<apps_listener::apps_params::Owned, apps_listener::apps_results::Owned> {
        let index = self.index();
        let mut request = listener.apps_request();
        let mut list = request.get().init_apps(index.apps.len() as u32);
        for (i, a) in index.apps.iter().enumerate() {
            write_app(list.reborrow().get(i as u32), a);
        }
        request
    }

    fn tell_all(hub: &Rc<Hub>) {
        let listeners: Vec<(u64, apps_listener::Client)> = hub.listeners.borrow().clone();
        for (id, listener) in listeners {
            let request = hub.apps_request(&listener);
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

    fn next_id(&self) -> u64 {
        let id = self.next_listener.get();
        self.next_listener.set(id + 1);
        id
    }

    fn add_listener(hub: &Rc<Hub>, listener: apps_listener::Client) -> u64 {
        let id = hub.next_id();
        hub.listeners.borrow_mut().push((id, listener.clone()));
        let request = hub.apps_request(&listener);
        tokio::task::spawn_local(async move {
            let _ = request.send().promise.await;
        });
        id
    }

    fn favorites_request(&self, listener: &favorites_listener::Client) -> capnp::capability::Request<favorites_listener::favorites_params::Owned, favorites_listener::favorites_results::Owned> {
        let settings = self.settings.borrow();
        let mut request = listener.favorites_request();
        set_texts(request.get().init_apps(settings.favorites.len() as u32), &settings.favorites);
        request
    }

    fn add_favorites_listener(hub: &Rc<Hub>, listener: favorites_listener::Client) -> u64 {
        let id = hub.next_id();
        hub.favorites_listeners.borrow_mut().push((id, listener.clone()));
        let request = hub.favorites_request(&listener);
        tokio::task::spawn_local(async move {
            let _ = request.send().promise.await;
        });
        id
    }

    fn tell_favorites(hub: &Rc<Hub>) {
        let listeners: Vec<(u64, favorites_listener::Client)> = hub.favorites_listeners.borrow().clone();
        for (id, listener) in listeners {
            let request = hub.favorites_request(&listener);
            let weak = Rc::downgrade(hub);
            tokio::task::spawn_local(async move {
                if request.send().promise.await.is_err() {
                    if let Some(hub) = weak.upgrade() {
                        hub.favorites_listeners.borrow_mut().retain(|(i, _)| *i != id);
                    }
                }
            });
        }
    }

    /// The settings changed: `change` gets the saved ones and gives the new ones (None: no change).
    /// Saved whole on a blocking thread, one change at a time; Some(the settings before) once saved,
    /// for the caller to tell its listeners. Not saved: the settings stay as they were.
    async fn change_settings(hub: &Rc<Hub>, change: impl FnOnce(&Settings) -> Option<Settings>) -> Result<Option<Settings>, String> {
        let _turn = hub.settings_changes.lock().await;
        let before = hub.settings.borrow().clone();
        let Some(next) = change(&before) else { return Ok(None) };
        if next == before {
            return Ok(None);
        }
        let (file, saved) = (hub.settings_file.clone(), next.clone());
        tokio::task::spawn_blocking(move || settings::save(&file, &saved)).await.map_err(|e| e.to_string())??;
        *hub.settings.borrow_mut() = next;
        Ok(Some(before))
    }

    /// A new list of favourites: saved with the other settings, then told to every listener
    async fn change_favorites(hub: &Rc<Hub>, change: impl FnOnce(&[String]) -> Vec<String>) -> Result<(), String> {
        let changed = Hub::change_settings(hub, |settings| {
            Some(Settings { favorites: change(&settings.favorites), ..settings.clone() })
        })
        .await?;
        if changed.is_some() {
            Hub::tell_favorites(hub);
        }
        Ok(())
    }

    fn pins_request(&self, key: &pins::ListName, listener: &pins_listener::Client) -> capnp::capability::Request<pins_listener::pins_params::Owned, pins_listener::pins_results::Owned> {
        let settings = self.settings.borrow();
        let list = settings.pins.get(key).map(Vec::as_slice).unwrap_or_default();
        let mut request = listener.pins_request();
        set_texts(request.get().init_apps(list.len() as u32), list);
        request
    }

    fn add_pins_listener(hub: &Rc<Hub>, key: pins::ListName, listener: pins_listener::Client) -> u64 {
        let id = hub.next_id();
        let request = hub.pins_request(&key, &listener);
        hub.pins_listeners.borrow_mut().push((id, key, listener));
        tokio::task::spawn_local(async move {
            let _ = request.send().promise.await;
        });
        id
    }

    /// The listeners of one list hear it again
    fn tell_pins(hub: &Rc<Hub>, key: &pins::ListName) {
        let listeners: Vec<(u64, pins_listener::Client)> =
            hub.pins_listeners.borrow().iter().filter(|(_, k, _)| k == key).map(|(i, _, l)| (*i, l.clone())).collect();
        for (id, listener) in listeners {
            let request = hub.pins_request(key, &listener);
            let weak = Rc::downgrade(hub);
            tokio::task::spawn_local(async move {
                if request.send().promise.await.is_err() {
                    if let Some(hub) = weak.upgrade() {
                        hub.pins_listeners.borrow_mut().retain(|(i, _, _)| *i != id);
                    }
                }
            });
        }
    }

    /// A list changed: `change` gets the saved list (None: never saved) and gives the new one (None:
    /// no change). Saved with the other settings, then told to the list's listeners.
    async fn change_pins(hub: &Rc<Hub>, key: &pins::ListName, change: impl FnOnce(Option<&Vec<String>>) -> Option<Vec<String>>) -> Result<(), String> {
        let changed = Hub::change_settings(hub, |settings| {
            let current = settings.pins.get(key);
            let list = change(current)?;
            if current.is_none() && list.is_empty() {
                return None;
            }
            let mut next = settings.clone();
            next.pins.insert(key.clone(), list);
            Some(next)
        })
        .await?;
        if changed.is_some() {
            Hub::tell_pins(hub, key);
        }
        Ok(())
    }

    fn drop_listener(&self, id: u64) {
        self.listeners.borrow_mut().retain(|(i, _)| *i != id);
        self.favorites_listeners.borrow_mut().retain(|(i, _)| *i != id);
        self.pins_listeners.borrow_mut().retain(|(i, _, _)| *i != id);
    }
}

/// A watch of the applications or the favourites; its end (cancel, drop, the client gone) removes
/// the listener
struct Handle {
    hub: Weak<Hub>,
    id: u64,
}

impl Drop for Handle {
    fn drop(&mut self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.drop_listener(self.id);
        }
    }
}

impl subscription::Server for Handle {
    async fn cancel(self: Rc<Self>, _: subscription::CancelParams, _: subscription::CancelResults) -> Result<(), capnp::Error> {
        if let Some(hub) = self.hub.upgrade() {
            hub.drop_listener(self.id);
        }
        Ok(())
    }
}

pub struct Service {
    hub: Rc<Hub>,
    starter: Rc<Starter>,
}

impl Service {
    pub fn client(hub: Rc<Hub>, starter: Rc<Starter>) -> app_service::Client {
        capnp_rpc::new_client(Service { hub, starter })
    }
}

/// The type of a file or URL: x-scheme-handler/<scheme> for a URL, inode/directory for a folder,
/// else what shared-mime-info says. Blocking (a stat, sometimes a look at the content).
fn type_of(mime: &MimeDb, item: &str) -> Result<String, String> {
    let Some(path) = launch::local_path(item) else {
        return match item.split_once(':') {
            Some((scheme, _)) if !scheme.is_empty() => Ok(format!("x-scheme-handler/{}", scheme.to_lowercase())),
            _ => Err(format!("“{item}” is neither a path nor a URL")),
        };
    };
    let meta = std::fs::metadata(&path).map_err(|_| format!("“{path}” does not exist"))?;
    if meta.is_dir() {
        return Ok("inode/directory".into());
    }
    use std::os::unix::fs::PermissionsExt;
    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(mime.type_of_file(std::path::Path::new(&path), &name, meta.len(), meta.permissions().mode() & 0o111 != 0))
}

impl app_service::Server for Service {
    async fn watch_apps(self: Rc<Self>, params: app_service::WatchAppsParams, mut results: app_service::WatchAppsResults) -> Result<(), capnp::Error> {
        let id = Hub::add_listener(&self.hub, params.get()?.get_listener()?);
        results.get().set_subscription(capnp_rpc::new_client(Handle { hub: Rc::downgrade(&self.hub), id }));
        Ok(())
    }

    async fn apps_for(self: Rc<Self>, params: app_service::AppsForParams, mut results: app_service::AppsForResults) -> Result<(), capnp::Error> {
        let mime_type = text(params.get()?.get_mime_type())?;
        let index = self.hub.index();
        let (default, apps) = index.apps_for(&self.hub.mime, &mime_type);
        let mut r = results.get();
        r.set_default_app(default.map(|a| a.id.as_str()).unwrap_or(""));
        let mut list = r.init_apps(apps.len() as u32);
        for (i, a) in apps.iter().enumerate() {
            write_app(list.reborrow().get(i as u32), a);
        }
        Ok(())
    }

    async fn set_default(self: Rc<Self>, params: app_service::SetDefaultParams, mut results: app_service::SetDefaultResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (mime_type, app) = (text(params.get_mime_type())?, text(params.get_app())?);
        let outcome = if mime_type.is_empty() || !mime_type.contains('/') {
            Err(format!("“{mime_type}” is not a type"))
        } else if !app.is_empty() && self.hub.index().get(&app).is_none() {
            Err(format!("“{app}” is not installed"))
        } else {
            let path = self.hub.dirs.user_mimeapps();
            let written = tokio::task::spawn_blocking(move || mimeapps::set_default(&path, &mime_type, &app)).await;
            match written {
                Ok(Ok(())) => {
                    // At once, not only when the change of the file is heard
                    let dirs = self.hub.dirs.clone();
                    if let Ok(index) = tokio::task::spawn_blocking(move || index::scan(&dirs)).await {
                        *self.hub.index.borrow_mut() = Arc::new(index);
                    }
                    Ok(())
                }
                Ok(Err(error)) => Err(format!("The choice was not saved: {error}")),
                Err(error) => Err(error.to_string()),
            }
        };
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn launch(self: Rc<Self>, params: app_service::LaunchParams, mut results: app_service::LaunchResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (id, uris, token) = (text(params.get_app())?, texts(params.get_uris())?, text(params.get_activation_token())?);
        let directory = text(params.get_working_directory())?;
        let prepared = match self.hub.index().get(&id) {
            Some(app) => launch::prepare(app, &uris, &token, terminals::default(&self.hub.index(), &self.hub.dirs)),
            None => Err(format!("“{id}” is not installed")),
        };
        let prepared = prepared.map(|mut starts| {
            if !directory.is_empty() {
                for start in &mut starts {
                    start.working_directory = directory.clone();
                }
            }
            starts
        });
        let outcome = match prepared {
            Ok(starts) => self.starter.start(starts).await,
            Err(error) => Err(error),
        };
        // In the session's log: the client may only show it for a moment, or not at all
        if let Err(error) = &outcome {
            eprintln!("maia-apps-service: not started {id}: {error}");
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn open(self: Rc<Self>, params: app_service::OpenParams, mut results: app_service::OpenResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (uris, token) = (texts(params.get_uris())?, text(params.get_activation_token())?);
        let mime = self.hub.mime.clone();
        let typed = {
            let uris = uris.clone();
            tokio::task::spawn_blocking(move || uris.iter().map(|u| type_of(&mime, u)).collect::<Vec<_>>())
                .await
                .map_err(|e| capnp::Error::failed(e.to_string()))?
        };
        let index = self.hub.index();
        // By application, in the order of the items: one start for each application
        let mut order: Vec<String> = Vec::new();
        let mut by_app: HashMap<String, Vec<String>> = HashMap::new();
        let mut errors: Vec<String> = Vec::new();
        for (uri, mime_type) in uris.iter().zip(typed) {
            match mime_type {
                Ok(mime_type) => match index.apps_for(&self.hub.mime, &mime_type).0 {
                    Some(app) => {
                        if !by_app.contains_key(&app.id) {
                            order.push(app.id.clone());
                        }
                        by_app.entry(app.id.clone()).or_default().push(uri.clone());
                    }
                    None => errors.push(format!("No application opens “{}” ({mime_type})", launch::local_path(uri).unwrap_or_else(|| uri.clone()))),
                },
                Err(error) => errors.push(error),
            }
        }
        let mut starts = Vec::new();
        for id in order {
            if let Some(app) = index.get(&id) {
                match launch::prepare(app, &by_app[&id], &token, terminals::default(&index, &self.hub.dirs)) {
                    Ok(mut more) => starts.append(&mut more),
                    Err(error) => errors.push(error),
                }
            }
        }
        if let Err(error) = self.starter.start(starts).await {
            errors.push(error);
        }
        for error in &errors {
            eprintln!("maia-apps-service: not opened: {error}");
        }
        let outcome = if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) };
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn terminals(self: Rc<Self>, _: app_service::TerminalsParams, mut results: app_service::TerminalsResults) -> Result<(), capnp::Error> {
        let index = self.hub.index();
        let list = terminals::list(&index);
        let default = terminals::default(&index, &self.hub.dirs);
        let mut r = results.get();
        r.set_default_terminal(default.map(|t| t.id.as_str()).unwrap_or(""));
        let mut apps = r.init_terminals(list.len() as u32);
        for (i, a) in list.iter().enumerate() {
            write_app(apps.reborrow().get(i as u32), a);
        }
        Ok(())
    }

    async fn set_default_terminal(
        self: Rc<Self>,
        params: app_service::SetDefaultTerminalParams,
        mut results: app_service::SetDefaultTerminalResults,
    ) -> Result<(), capnp::Error> {
        let id = text(params.get()?.get_app())?;
        let index = self.hub.index();
        let outcome = match terminals::list(&index).into_iter().find(|t| t.id == id) {
            Some(terminal) => {
                let (dirs, terminal) = (self.hub.dirs.clone(), terminal.clone());
                tokio::task::spawn_blocking(move || terminals::set_default(&dirs, &terminal))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            }
            None => Err(format!("“{id}” is not an installed terminal")),
        };
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn open_terminal(self: Rc<Self>, params: app_service::OpenTerminalParams, mut results: app_service::OpenTerminalResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (folder, token) = (text(params.get_folder())?, text(params.get_activation_token())?);
        let prepared = if !std::path::Path::new(&folder).is_dir() {
            Err(format!("“{folder}” is not a folder"))
        } else {
            match terminals::default(&self.hub.index(), &self.hub.dirs) {
                Some(terminal) => terminals::open_in(terminal, &folder, &token),
                None => Err("No terminal is installed".to_string()),
            }
        };
        let outcome = match prepared {
            Ok(start) => self.starter.start(vec![start]).await,
            Err(error) => Err(error),
        };
        if let Err(error) = &outcome {
            eprintln!("maia-apps-service: no terminal in {folder}: {error}");
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn watch_favorites(self: Rc<Self>, params: app_service::WatchFavoritesParams, mut results: app_service::WatchFavoritesResults) -> Result<(), capnp::Error> {
        let id = Hub::add_favorites_listener(&self.hub, params.get()?.get_listener()?);
        results.get().set_subscription(capnp_rpc::new_client(Handle { hub: Rc::downgrade(&self.hub), id }));
        Ok(())
    }

    async fn add_favorite(self: Rc<Self>, params: app_service::AddFavoriteParams, mut results: app_service::AddFavoriteResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (app, before) = (text(params.get_app())?, text(params.get_before())?);
        // Only an installed application becomes one (it may stay one after it is removed)
        let outcome = match self.favorite_id(&app) {
            Ok(()) if self.hub.index().get(&app).is_none() => Err(format!("“{app}” is not installed")),
            Ok(()) => Hub::change_favorites(&self.hub, |list| favorites::insert(list, &app, &before)).await,
            Err(error) => Err(error),
        };
        if let Err(error) = &outcome {
            eprintln!("maia-apps-service: favourite not added: {error}");
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn watch_pins(self: Rc<Self>, params: app_service::WatchPinsParams, mut results: app_service::WatchPinsResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let key = pin_key(params.get_list()?)?.map_err(capnp::Error::failed)?;
        let mut defaults: Vec<Vec<String>> = Vec::new();
        for group in params.get_defaults()? {
            defaults.push(texts(group)?);
        }
        // A list never saved starts as the shell's defaults, saved at once
        if !defaults.is_empty() {
            let index = self.hub.index();
            let seeded = Hub::change_pins(&self.hub, &key, |current| match current {
                Some(_) => None,
                None => Some(pins::from_defaults(&defaults, |app| index.get(app).is_some())),
            })
            .await;
            if let Err(error) = seeded {
                eprintln!("maia-apps-service: pinned applications ({key}) not saved: {error}");
            }
        }
        let id = Hub::add_pins_listener(&self.hub, key, params.get_listener()?);
        results.get().set_subscription(capnp_rpc::new_client(Handle { hub: Rc::downgrade(&self.hub), id }));
        Ok(())
    }

    async fn pin(self: Rc<Self>, params: app_service::PinParams, mut results: app_service::PinResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (app, before) = (text(params.get_app())?, text(params.get_before())?);
        // Only an installed application is pinned (it stays pinned after it is removed)
        let outcome = match (pin_key(params.get_list()?)?, self.favorite_id(&app)) {
            (Err(error), _) | (_, Err(error)) => Err(error),
            (Ok(_), Ok(())) if self.hub.index().get(&app).is_none() => Err(format!("“{app}” is not installed")),
            (Ok(key), Ok(())) => {
                Hub::change_pins(&self.hub, &key, |current| Some(pins::insert(current.map(Vec::as_slice).unwrap_or_default(), &app, &before))).await
            }
        };
        if let Err(error) = &outcome {
            eprintln!("maia-apps-service: not pinned: {error}");
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn unpin(self: Rc<Self>, params: app_service::UnpinParams, mut results: app_service::UnpinResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let app = text(params.get_app())?;
        let outcome = match pin_key(params.get_list()?)? {
            Err(error) => Err(error),
            Ok(key) => Hub::change_pins(&self.hub, &key, |current| current.map(|list| pins::remove(list, &app))).await,
        };
        if let Err(error) = &outcome {
            eprintln!("maia-apps-service: not unpinned: {error}");
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn remove_favorite(self: Rc<Self>, params: app_service::RemoveFavoriteParams, mut results: app_service::RemoveFavoriteResults) -> Result<(), capnp::Error> {
        let app = text(params.get()?.get_app())?;
        let outcome = Hub::change_favorites(&self.hub, |list| favorites::remove(list, &app)).await;
        if let Err(error) = &outcome {
            eprintln!("maia-apps-service: favourite not removed: {error}");
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }
}

/// The name of a list in a request
fn pin_key(list: pin_list::Reader) -> capnp::Result<Result<pins::ListName, String>> {
    let scope = match list.get_scope()? {
        crate::apps_capnp::PinScope::Global => pins::Scope::Global,
        crate::apps_capnp::PinScope::Frontend => pins::Scope::Frontend,
    };
    Ok(pins::key(scope, &text(list.get_frontend())?, &text(list.get_panel())?))
}

impl Service {
    fn favorite_id(&self, app: &str) -> Result<(), String> {
        if app.is_empty() || !app.ends_with(".desktop") {
            Err(format!("“{app}” is not a desktop entry id"))
        } else {
            Ok(())
        }
    }
}

/// Serves one client connection in the background
pub fn serve(stream: tokio::net::UnixStream, bootstrap: capnp::capability::Client) {
    let (reader, writer) = stream.compat().split();
    let network = twoparty::VatNetwork::new(
        futures::io::BufReader::new(reader),
        futures::io::BufWriter::new(writer),
        rpc_twoparty_capnp::Side::Server,
        Default::default(),
    );
    let rpc_system = RpcSystem::new(Box::new(network), Some(bootstrap));
    tokio::task::spawn_local(async move {
        let _ = rpc_system.await;
    });
}
