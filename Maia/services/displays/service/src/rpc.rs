//! The Cap'n Proto side of the service (contract ../contract/displays.capnp).
//!
//! `Hub` holds the decisions (displays.rs) and the listeners. The backend's events go in through
//! `Hub::run`; whenever the state changes, every listener gets it whole (it is small and changes
//! seldom). A layout the screens need (a new or a known set) is sent to the backend from here.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use tokio::sync::{mpsc, oneshot};
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::backend::{Applied, BackendEvent, Command};
use crate::displays::{Displays, State};
use crate::displays_capnp::{self as d, displays_listener, displays_service, subscription};
use crate::layout::{Layout, OutputConfig};
use crate::model::Transform;

pub struct Hub {
    displays: Displays,
    listeners: Vec<(u64, displays_listener::Client)>,
    next_listener: u64,
    commands: mpsc::UnboundedSender<Command>,
}

pub type HubRef = Rc<RefCell<Hub>>;

impl Hub {
    pub fn new(displays: Displays, commands: mpsc::UnboundedSender<Command>) -> HubRef {
        Rc::new(RefCell::new(Hub { displays, listeners: Vec::new(), next_listener: 0, commands }))
    }

    pub fn state(&self) -> &State {
        self.displays.state()
    }

    /// The backend's events, until it ends
    pub async fn run(hub: HubRef, mut events: mpsc::UnboundedReceiver<BackendEvent>) {
        while let Some(event) = events.recv().await {
            match event {
                BackendEvent::Outputs { outputs, primary } => {
                    let to_apply = hub.borrow_mut().displays.outputs_changed(outputs, primary);
                    if let Some(layout) = to_apply {
                        Self::send_apply(&hub, layout);
                    }
                    Self::notify(&hub);
                }
            }
        }
        hub.borrow_mut().displays.set_available(false);
        Self::notify(&hub);
    }

    /// A layout of the set (remembered or default): the answer only goes to the log
    fn send_apply(hub: &HubRef, layout: Layout) {
        let (reply, answer) = oneshot::channel();
        if hub.borrow().commands.send(Command::Apply { layout, test_only: false, reply }).is_err() {
            return;
        }
        tokio::task::spawn_local(async move {
            match answer.await {
                Ok(Applied::Done) | Ok(Applied::Cancelled) | Err(_) => {}
                Ok(other) => eprintln!("maia-displays-service: the layout of the screens was not applied: {other:?}"),
            }
        });
    }

    /// A layout a client chose, to the compositor; taken, it is the set's from now on
    async fn apply_chosen(hub: &HubRef, layout: Layout, test_only: bool) -> Applied {
        let (reply, answer) = oneshot::channel();
        let sent = hub.borrow().commands.send(Command::Apply { layout: layout.clone(), test_only, reply });
        let applied = if sent.is_ok() { answer.await.unwrap_or(Applied::Unavailable) } else { Applied::Unavailable };
        if applied == Applied::Done && !test_only {
            hub.borrow_mut().displays.applied(layout);
            Self::notify(hub);
        }
        applied
    }

    fn notify(hub: &HubRef) {
        let this = hub.borrow();
        for (_, listener) in &this.listeners {
            let mut request = listener.changed_request();
            write_state(request.get().init_state(), this.displays.state());
            tokio::task::spawn_local(async move {
                let _ = request.send().promise.await;
            });
        }
    }

    fn add_listener(hub: &HubRef, listener: displays_listener::Client) -> u64 {
        let mut this = hub.borrow_mut();
        let id = this.next_listener;
        this.next_listener += 1;
        let mut request = listener.changed_request();
        write_state(request.get().init_state(), this.displays.state());
        tokio::task::spawn_local(async move {
            let _ = request.send().promise.await;
        });
        this.listeners.push((id, listener));
        id
    }

    fn remove_listener(&mut self, id: u64) {
        self.listeners.retain(|(i, _)| *i != id);
    }
}

fn write_state(mut b: d::state::Builder, state: &State) {
    b.set_available(state.available);
    b.set_backend(&state.backend);
    b.set_can_configure(state.can_configure);
    b.set_primary(&state.primary);
    b.set_remembered(state.remembered);
    let mut outputs = b.init_outputs(state.outputs.len() as u32);
    for (i, o) in state.outputs.iter().enumerate() {
        let mut ob = outputs.reborrow().get(i as u32);
        ob.set_id(&o.id);
        ob.set_name(&o.name);
        ob.set_description(&o.description);
        ob.set_make(&o.make);
        ob.set_model(&o.model);
        ob.set_serial(&o.serial);
        ob.set_built_in(o.built_in);
        ob.set_physical_width(o.physical_width);
        ob.set_physical_height(o.physical_height);
        ob.set_enabled(o.enabled);
        ob.set_current_mode(o.current_mode.map(|m| m as i32).unwrap_or(-1));
        ob.set_x(o.x);
        ob.set_y(o.y);
        ob.set_scale(o.scale);
        ob.set_transform(transform_to(o.transform));
        let mut modes = ob.init_modes(o.modes.len() as u32);
        for (j, m) in o.modes.iter().enumerate() {
            let mut mb = modes.reborrow().get(j as u32);
            mb.set_width(m.width);
            mb.set_height(m.height);
            mb.set_refresh(m.refresh);
            mb.set_preferred(m.preferred);
        }
    }
}

fn transform_to(t: Transform) -> d::Transform {
    use d::Transform as T;
    match t {
        Transform::Normal => T::Normal,
        Transform::Rotate90 => T::Rotate90,
        Transform::Rotate180 => T::Rotate180,
        Transform::Rotate270 => T::Rotate270,
        Transform::Flipped => T::Flipped,
        Transform::Flipped90 => T::Flipped90,
        Transform::Flipped180 => T::Flipped180,
        Transform::Flipped270 => T::Flipped270,
    }
}

fn transform_from(t: d::Transform) -> Transform {
    use d::Transform as T;
    match t {
        T::Normal => Transform::Normal,
        T::Rotate90 => Transform::Rotate90,
        T::Rotate180 => Transform::Rotate180,
        T::Rotate270 => Transform::Rotate270,
        T::Flipped => Transform::Flipped,
        T::Flipped90 => Transform::Flipped90,
        T::Flipped180 => Transform::Flipped180,
        T::Flipped270 => Transform::Flipped270,
    }
}

fn read_layout(r: d::layout::Reader) -> Result<Layout, capnp::Error> {
    let mut layout = Layout { primary: r.get_primary()?.to_string()?, ..Default::default() };
    for o in r.get_outputs()? {
        let mode = o.get_mode()?;
        layout.outputs.insert(
            o.get_id()?.to_string()?,
            OutputConfig {
                enabled: o.get_enabled(),
                width: mode.get_width(),
                height: mode.get_height(),
                refresh: mode.get_refresh(),
                x: o.get_x(),
                y: o.get_y(),
                scale: o.get_scale(),
                transform: transform_from(o.get_transform().unwrap_or(d::Transform::Normal)),
            },
        );
    }
    Ok(layout)
}

fn result_of(applied: Applied) -> (d::ErrorCode, String) {
    match applied {
        Applied::Done => (d::ErrorCode::None, String::new()),
        Applied::Failed(message) => (d::ErrorCode::Failed, message),
        Applied::Cancelled => (d::ErrorCode::Cancelled, "the screens changed meanwhile".into()),
        Applied::Unavailable => (d::ErrorCode::Unavailable, "the compositor connection is gone".into()),
    }
}

fn set_result(mut b: d::result::Builder, error: d::ErrorCode, message: &str) {
    b.set_error(error);
    b.set_message(message);
}

struct SubscriptionImpl {
    hub: Weak<RefCell<Hub>>,
    id: u64,
}

impl Drop for SubscriptionImpl {
    fn drop(&mut self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.borrow_mut().remove_listener(self.id);
        }
    }
}

impl subscription::Server for SubscriptionImpl {}

pub struct DisplaysService {
    hub: HubRef,
}

impl DisplaysService {
    pub fn client(hub: HubRef) -> displays_service::Client {
        capnp_rpc::new_client(DisplaysService { hub })
    }
}

impl displays_service::Server for DisplaysService {
    async fn info(self: Rc<Self>, _: displays_service::InfoParams, mut results: displays_service::InfoResults) -> Result<(), capnp::Error> {
        let mut b = results.get();
        b.set_backend(&self.hub.borrow().state().backend);
        b.set_service_version(env!("CARGO_PKG_VERSION"));
        Ok(())
    }

    async fn watch(self: Rc<Self>, params: displays_service::WatchParams, mut results: displays_service::WatchResults) -> Result<(), capnp::Error> {
        let listener = params.get()?.get_listener()?;
        let id = Hub::add_listener(&self.hub, listener);
        results.get().set_subscription(capnp_rpc::new_client(SubscriptionImpl { hub: Rc::downgrade(&self.hub), id }));
        Ok(())
    }

    async fn apply(self: Rc<Self>, params: displays_service::ApplyParams, mut results: displays_service::ApplyResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let test_only = params.get_test_only();
        let layout = read_layout(params.get_layout()?)?;
        let checked = {
            let hub = self.hub.borrow();
            if !hub.state().can_configure {
                set_result(results.get().init_result(), d::ErrorCode::NotSupported, "the compositor's screens are configured elsewhere");
                return Ok(());
            }
            hub.displays.check(layout)
        };
        let layout = match checked {
            Ok(layout) => layout,
            Err(message) => {
                set_result(results.get().init_result(), d::ErrorCode::InvalidArgument, &message);
                return Ok(());
            }
        };
        let (code, message) = result_of(Hub::apply_chosen(&self.hub, layout, test_only).await);
        set_result(results.get().init_result(), code, &message);
        Ok(())
    }

    async fn set_primary(self: Rc<Self>, params: displays_service::SetPrimaryParams, mut results: displays_service::SetPrimaryResults) -> Result<(), capnp::Error> {
        let id = params.get()?.get_id()?.to_string()?;
        let outcome = {
            let mut hub = self.hub.borrow_mut();
            if hub.state().can_configure { hub.displays.set_primary(&id) } else { Err("not here".into()) }
        };
        match outcome {
            Ok(None) => {
                Hub::notify(&self.hub);
                set_result(results.get().init_result(), d::ErrorCode::None, "");
            }
            // The compositor keeps the order of the screens (KWin)
            Ok(Some(layout)) => {
                let (code, message) = result_of(Hub::apply_chosen(&self.hub, layout, false).await);
                set_result(results.get().init_result(), code, &message);
            }
            Err(message) => {
                let code = if self.hub.borrow().state().can_configure { d::ErrorCode::NotFound } else { d::ErrorCode::NotSupported };
                set_result(results.get().init_result(), code, &message);
            }
        }
        Ok(())
    }
}

pub fn serve(stream: tokio::net::UnixStream, service: displays_service::Client) {
    let (reader, writer) = stream.compat().split();
    let network = twoparty::VatNetwork::new(
        futures::io::BufReader::new(reader),
        futures::io::BufWriter::new(writer),
        rpc_twoparty_capnp::Side::Server,
        Default::default(),
    );
    let rpc_system = RpcSystem::new(Box::new(network), Some(service.client));
    tokio::task::spawn_local(async move {
        if let Err(error) = rpc_system.await {
            eprintln!("maia-displays-service: connection ended: {error}");
        }
    });
}
