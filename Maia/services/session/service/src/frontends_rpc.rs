//! The Cap'n Proto side of the frontends (contract ../contract/frontends.capnp), on its own socket.
//!
//! `FrontendsHub` holds what the clients see (the frontends installed, the active one, the switch
//! under way) and who listens. The session (session.rs) changes it only through its setters; the
//! listeners get the whole state once per turn of the event loop, after every real change, and a new
//! listener at once. switchTo and shown go to the session's event loop as Events: a switch is
//! answered when it has ended.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use tokio::sync::{mpsc, oneshot};
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::frontends::Frontend;
use crate::frontends_capnp::{self as f, frontends_service, listener, subscription};
use crate::model::{ErrorCode, Outcome};
use crate::session::Event;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No shell in this session
    None,
    Starting,
    Running,
    Switching,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub frontends: Vec<Frontend>,
    pub active: String,
    pub pending: String,
    pub phase: Phase,
}

pub struct FrontendsHub {
    view: RefCell<View>,
    listeners: RefCell<Vec<(u64, listener::Client)>>,
    next_listener: Cell<u64>,
    notify_scheduled: Cell<bool>,
}

pub type FrontendsHubRef = Rc<FrontendsHub>;

fn log(message: impl AsRef<str>) {
    eprintln!("maia-session-service: frontends: {}", message.as_ref());
}

impl FrontendsHub {
    pub fn new(frontends: Vec<Frontend>) -> FrontendsHubRef {
        Rc::new(FrontendsHub {
            view: RefCell::new(View { frontends, active: String::new(), pending: String::new(), phase: Phase::None }),
            listeners: RefCell::new(Vec::new()),
            next_listener: Cell::new(1),
            notify_scheduled: Cell::new(false),
        })
    }

    pub fn view(&self) -> View {
        self.view.borrow().clone()
    }

    pub fn find(&self, id: &str) -> Option<Frontend> {
        self.view.borrow().frontends.iter().find(|f| f.id == id).cloned()
    }

    /// Changes the view; the listeners hear of it when it really changed
    pub fn change(hub: &FrontendsHubRef, change: impl FnOnce(&mut View)) {
        let changed = {
            let mut view = hub.view.borrow_mut();
            let before = view.clone();
            change(&mut view);
            *view != before
        };
        if changed {
            FrontendsHub::tell_all(hub);
        }
    }

    /// Every listener gets the state, once per turn of the event loop
    fn tell_all(hub: &FrontendsHubRef) {
        if hub.notify_scheduled.replace(true) {
            return;
        }
        let weak = Rc::downgrade(hub);
        tokio::task::spawn_local(async move {
            tokio::task::yield_now().await;
            let Some(hub) = weak.upgrade() else { return };
            hub.notify_scheduled.set(false);
            let listeners: Vec<(u64, listener::Client)> = hub.listeners.borrow().clone();
            for (id, listener) in listeners {
                FrontendsHub::send(&hub, id, &listener);
            }
        });
    }

    fn send(hub: &FrontendsHubRef, id: u64, listener: &listener::Client) {
        let mut request = listener.changed_request();
        write_state(request.get().init_state(), &hub.view.borrow());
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

    fn add_listener(hub: &FrontendsHubRef, listener: listener::Client) -> u64 {
        let id = hub.next_listener.get();
        hub.next_listener.set(id + 1);
        hub.listeners.borrow_mut().push((id, listener.clone()));
        FrontendsHub::send(hub, id, &listener);
        id
    }
}

fn write_state(mut b: f::state::Builder, view: &View) {
    let mut list = b.reborrow().init_frontends(view.frontends.len() as u32);
    for (i, frontend) in view.frontends.iter().enumerate() {
        let mut e = list.reborrow().get(i as u32);
        e.set_id(&frontend.id);
        e.set_name(&frontend.name);
        e.set_description(&frontend.description);
        e.set_icon(&frontend.icon);
        e.set_preview(&frontend.preview);
        let mut form_factors = e.reborrow().init_form_factors(frontend.form_factors.len() as u32);
        for (j, form_factor) in frontend.form_factors.iter().enumerate() {
            form_factors.set(j as u32, form_factor);
        }
        e.set_version(&frontend.version);
        e.set_directory(frontend.directory.display().to_string());
    }
    b.set_active(&view.active);
    b.set_pending(&view.pending);
    b.set_phase(match view.phase {
        Phase::None => f::Phase::None,
        Phase::Starting => f::Phase::Starting,
        Phase::Running => f::Phase::Running,
        Phase::Switching => f::Phase::Switching,
    });
}

fn write_result(mut b: f::result::Builder, outcome: &Outcome) {
    b.set_error(match outcome.error {
        ErrorCode::None => f::ErrorCode::None,
        ErrorCode::NotFound => f::ErrorCode::NotFound,
        ErrorCode::Busy | ErrorCode::NotAllowed => f::ErrorCode::Busy,
        ErrorCode::NotSupported | ErrorCode::Failed => f::ErrorCode::Failed,
    });
    b.set_message(&outcome.message);
}

fn text(reader: capnp::Result<capnp::text::Reader>) -> capnp::Result<String> {
    Ok(reader?.to_string()?)
}

/// A watch of the state; its end (dropped, the client gone) removes the listener
struct SubscriptionImpl {
    hub: Weak<FrontendsHub>,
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

pub struct FrontendsService {
    hub: FrontendsHubRef,
    events: mpsc::UnboundedSender<Event>,
}

impl FrontendsService {
    pub fn client(hub: FrontendsHubRef, events: mpsc::UnboundedSender<Event>) -> frontends_service::Client {
        capnp_rpc::new_client(FrontendsService { hub, events })
    }
}

impl frontends_service::Server for FrontendsService {
    async fn watch(self: Rc<Self>, params: frontends_service::WatchParams, mut results: frontends_service::WatchResults) -> Result<(), capnp::Error> {
        let id = FrontendsHub::add_listener(&self.hub, params.get()?.get_listener()?);
        results.get().set_subscription(capnp_rpc::new_client(SubscriptionImpl { hub: Rc::downgrade(&self.hub), id }));
        Ok(())
    }

    async fn switch_to(self: Rc<Self>, params: frontends_service::SwitchToParams, mut results: frontends_service::SwitchToResults) -> Result<(), capnp::Error> {
        let id = text(params.get()?.get_id())?;
        let (reply, answer) = oneshot::channel();
        let outcome = if self.events.send(Event::SwitchFrontend(id.clone(), reply)).is_err() {
            Outcome::error(ErrorCode::Busy, "the session is ending")
        } else {
            answer.await.unwrap_or_else(|_| Outcome::error(ErrorCode::Busy, "the session is ending"))
        };
        if outcome.error != ErrorCode::None {
            log(format!("not switched to {id}: {}", outcome.message));
        }
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn shown(self: Rc<Self>, params: frontends_service::ShownParams, _: frontends_service::ShownResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let frontend = text(params.get_frontend())?;
        let _ = self.events.send(Event::ShellShown { frontend, pid: params.get_pid() });
        Ok(())
    }
}

/// Serves one client connection in the background
pub fn serve(stream: tokio::net::UnixStream, service: frontends_service::Client) {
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
