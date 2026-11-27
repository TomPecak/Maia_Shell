//! The watcher: org.kde.StatusNotifierWatcher and org.freedesktop.StatusNotifierWatcher at
//! /StatusNotifierWatcher on the session bus, where applications register their items, and the
//! host side of it.
//!
//! The service is the session's watcher and its only host: it says a host is there
//! (IsStatusNotifierHostRegistered, which Qt and libappindicator check before they show an item at
//! all), and reads every registered item itself.
//!
//! Both names of the protocol (protocol.rs) are one watcher: one object with both interfaces, one
//! list of items (an application may register through either and is listed by both), the signals
//! sent through both.
//!
//! When another program keeps one of the names (Plasma's kded module in a session that runs it),
//! the service waits in that name's queue and is a host of that watcher meanwhile: it registers
//! with it, takes its items and follows its signals. When the other watcher ends, the bus gives the
//! name to the service, and applications register again with it (they watch the name).
//!
//! zbus calls the methods from its own tasks, which must be Send; the hub is not. So a method only
//! hands a `WatcherCall` to the hub's task (`run_calls`); the properties are read from a shared
//! state the hub keeps; signals go out in the hub's order (`run_signals`).

use std::sync::{Arc, Mutex};

use futures::StreamExt;
use tokio::sync::mpsc;
use zbus::fdo::RequestNameReply;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::hub::{Address, Hub, HubRef, WatcherSignal, WatcherState};
use crate::protocol::Flavor;

pub const PATH: &str = "/StatusNotifierWatcher";
pub const PROTOCOL_VERSION: i32 = 0;

/// A call of a D-Bus client, for the hub's task
#[derive(Debug)]
pub enum WatcherCall {
    RegisterItem(Address),
    RegisterHost(String),
    NameGone(String),
}

/// What both interfaces share
#[derive(Clone)]
struct Shared {
    calls: mpsc::UnboundedSender<WatcherCall>,
    state: Arc<Mutex<WatcherState>>,
}

fn sender_of(header: &Header<'_>) -> String {
    header.sender().map(|s| s.to_string()).unwrap_or_default()
}

fn gone() -> zbus::fdo::Error {
    zbus::fdo::Error::Failed("the tray service is ending".into())
}

impl Shared {
    fn register_item(&self, sender: String, service: String) -> zbus::fdo::Result<()> {
        let address = Address::from_registration(&sender, &service)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("\"{service}\" is neither a bus name nor an object path")))?;
        self.calls.send(WatcherCall::RegisterItem(address)).map_err(|_| gone())
    }

    fn register_host(&self, sender: String, service: String) -> zbus::fdo::Result<()> {
        let name = if service.trim().is_empty() { sender } else { service.trim().to_string() };
        self.calls.send(WatcherCall::RegisterHost(name)).map_err(|_| gone())
    }

    fn items(&self) -> Vec<String> {
        self.state.lock().unwrap().items.clone()
    }
}

/// One interface of the watcher, under the name `$name`: the same methods, properties and
/// signals for both (the interface macro takes its name as a literal)
macro_rules! watcher_interface {
    ($type:ident, $name:tt) => {
        pub struct $type(Shared);

        #[zbus::interface(name = $name)]
        impl $type {
            async fn register_status_notifier_item(&self, #[zbus(header)] header: Header<'_>, service: String) -> zbus::fdo::Result<()> {
                self.0.register_item(sender_of(&header), service)
            }

            async fn register_status_notifier_host(&self, #[zbus(header)] header: Header<'_>, service: String) -> zbus::fdo::Result<()> {
                self.0.register_host(sender_of(&header), service)
            }

            #[zbus(property)]
            fn registered_status_notifier_items(&self) -> Vec<String> {
                self.0.items()
            }

            /// We are a host, always
            #[zbus(property)]
            fn is_status_notifier_host_registered(&self) -> bool {
                true
            }

            #[zbus(property)]
            fn protocol_version(&self) -> i32 {
                PROTOCOL_VERSION
            }

            #[zbus(signal)]
            async fn status_notifier_item_registered(emitter: &SignalEmitter<'_>, service: &str) -> zbus::Result<()>;

            #[zbus(signal)]
            async fn status_notifier_item_unregistered(emitter: &SignalEmitter<'_>, service: &str) -> zbus::Result<()>;

            #[zbus(signal)]
            async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

            #[zbus(signal)]
            async fn status_notifier_host_unregistered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
        }
    };
}

watcher_interface!(KdeWatcher, "org.kde.StatusNotifierWatcher");
watcher_interface!(FreedesktopWatcher, "org.freedesktop.StatusNotifierWatcher");

/// Which of the watcher's names are the service's
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Names {
    pub kde: bool,
    pub freedesktop: bool,
}

/// Serves the watcher on `connection` and connects it to the hub, then takes both of the watcher's
/// names (or waits for one another program keeps, a host of that watcher meanwhile). Everything
/// runs in the background of the current LocalSet. Returns which names are the service's now.
pub async fn serve(connection: &zbus::Connection, hub: &HubRef) -> zbus::Result<Names> {
    let (calls, call_receiver) = mpsc::unbounded_channel();
    let (out, out_receiver) = mpsc::unbounded_channel();
    let shared = Shared { calls: calls.clone(), state: hub.borrow().watcher_state() };
    let server = connection.object_server();
    server.at(PATH, KdeWatcher(shared.clone())).await?;
    server.at(PATH, FreedesktopWatcher(shared)).await?;
    hub.borrow_mut().set_watcher_out(out);
    tokio::task::spawn_local(run_calls(hub.clone(), call_receiver));
    tokio::task::spawn_local(run_signals(connection.clone(), out_receiver));
    // Before the names are taken: an item that registers at once is followed from the start
    watch_owners(connection, calls).await?;

    let mut names = Names::default();
    for flavor in Flavor::ALL {
        let host = flavor.host_name();
        if let Err(error) = connection.request_name(host.as_str()).await {
            eprintln!("maia-tray-service: {host}: {error}");
        }
        // In the queue, without replacing: a watcher that runs is left alone (and zbus's default
        // flags would replace it)
        let reply = connection.request_name_with_flags(flavor.watcher_name(), enumflags2::BitFlags::empty()).await?;
        let ours = matches!(reply, RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner);
        match flavor {
            Flavor::Kde => names.kde = ours,
            Flavor::Freedesktop => names.freedesktop = ours,
        }
        if !ours {
            eprintln!("maia-tray-service: another program is {}; a host of it until it ends", flavor.watcher_name());
            tokio::task::spawn_local(follow_other_watcher(connection.clone(), hub.clone(), flavor));
        }
    }
    Ok(names)
}

async fn run_calls(hub: HubRef, mut calls: mpsc::UnboundedReceiver<WatcherCall>) {
    while let Some(call) = calls.recv().await {
        match call {
            WatcherCall::RegisterItem(address) => {
                Hub::add_item(&hub, address);
            }
            WatcherCall::RegisterHost(name) => Hub::add_host(&hub, name),
            WatcherCall::NameGone(name) => Hub::name_gone(&hub, &name),
        }
    }
}

/// Sends the watcher's signals in the hub's order, through both interfaces
async fn run_signals(connection: zbus::Connection, mut out: mpsc::UnboundedReceiver<WatcherSignal>) {
    let Ok(emitter) = SignalEmitter::new(&connection, PATH) else { return };
    while let Some(signal) = out.recv().await {
        let result = match &signal {
            WatcherSignal::ItemRegistered(service) => {
                let kde = KdeWatcher::status_notifier_item_registered(&emitter, service).await;
                kde.and(FreedesktopWatcher::status_notifier_item_registered(&emitter, service).await)
            }
            WatcherSignal::ItemUnregistered(service) => {
                let kde = KdeWatcher::status_notifier_item_unregistered(&emitter, service).await;
                kde.and(FreedesktopWatcher::status_notifier_item_unregistered(&emitter, service).await)
            }
            WatcherSignal::HostRegistered => {
                let kde = KdeWatcher::status_notifier_host_registered(&emitter).await;
                kde.and(FreedesktopWatcher::status_notifier_host_registered(&emitter).await)
            }
            WatcherSignal::HostUnregistered => {
                let kde = KdeWatcher::status_notifier_host_unregistered(&emitter).await;
                kde.and(FreedesktopWatcher::status_notifier_host_unregistered(&emitter).await)
            }
        };
        if let Err(error) = result {
            eprintln!("maia-tray-service: D-Bus signal: {error}");
        }
    }
}

/// Names that leave the bus: their items and hosts go
async fn watch_owners(connection: &zbus::Connection, calls: mpsc::UnboundedSender<WatcherCall>) -> zbus::Result<()> {
    let proxy = zbus::fdo::DBusProxy::new(connection).await?;
    let mut changes = proxy.receive_name_owner_changed().await?;
    tokio::task::spawn_local(async move {
        while let Some(change) = changes.next().await {
            let Ok(args) = change.args() else { continue };
            // Gone, or another owner now (another process behind the same name: it registers anew)
            if args.old_owner().is_some() && calls.send(WatcherCall::NameGone(args.name().to_string())).is_err() {
                return;
            }
        }
    });
    Ok(())
}

/// The service string of a Registered/Unregistered signal of another watcher
fn signal_service(message: &zbus::Message) -> Option<String> {
    message.body().deserialize::<String>().ok()
}

/// A host of another program's watcher of `flavor`: its items are ours to show, until the bus
/// gives us its name
async fn follow_other_watcher(connection: zbus::Connection, hub: HubRef, flavor: Flavor) {
    let name = flavor.watcher_name();
    let Ok(dbus) = zbus::fdo::DBusProxy::new(&connection).await else { return };
    let Ok(mut acquired) = dbus.receive_name_acquired().await else { return };
    let built = zbus::proxy::Builder::<zbus::Proxy>::new(&connection)
        .destination(name)
        .and_then(|b| b.path(PATH))
        .and_then(|b| b.interface(name))
        .map(|b| b.cache_properties(zbus::proxy::CacheProperties::No).build());
    let Ok(other) = (match built {
        Ok(future) => future.await,
        Err(error) => Err(error),
    }) else {
        return;
    };
    let (Ok(mut registered), Ok(mut unregistered)) =
        (other.receive_signal("StatusNotifierItemRegistered").await, other.receive_signal("StatusNotifierItemUnregistered").await)
    else {
        return;
    };
    let add = |service: &str| {
        // The watcher lists "name/path", or a bare name with the usual path
        if let Some(address) = Address::from_registration("", service) {
            Hub::add_item(&hub, address);
        }
    };
    if let Err(error) = other.call_method("RegisterStatusNotifierHost", &(flavor.host_name(),)).await {
        eprintln!("maia-tray-service: registering with the other {name}: {error}");
    }
    for service in other.get_property::<Vec<String>>("RegisteredStatusNotifierItems").await.unwrap_or_default() {
        add(&service);
    }
    loop {
        tokio::select! {
            Some(message) = registered.next() => {
                if let Some(service) = signal_service(&message) {
                    add(&service);
                }
            }
            Some(message) = unregistered.next() => {
                if let Some(service) = signal_service(&message) {
                    Hub::remove_service(&hub, &service);
                }
            }
            Some(signal) = acquired.next() => {
                if signal.args().is_ok_and(|a| a.name() == name) {
                    eprintln!("maia-tray-service: {name} now");
                    return;
                }
            }
            else => return,
        }
    }
}
