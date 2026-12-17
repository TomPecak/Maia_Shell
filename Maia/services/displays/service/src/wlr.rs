//! Backend for wlroots compositors (Wayfire, Sway, …): wlr-output-management-unstable-v1, the
//! protocol of wlr-randr and kanshi.
//!
//! The compositor announces every screen (a head) with its modes and state, and ends every batch of
//! changes with `done`; the backend then sends the screens whole. A layout becomes one
//! configuration: every head enabled (with its mode, position, scale, transform) or disabled, then
//! `test` or `apply`; the compositor answers succeeded, failed or cancelled (the screens changed
//! meanwhile, the serial is old).
//!
//! The Wayland socket is watched by tokio through a descriptor of its own: a dup of the connection's
//! socket made into a tokio UnixStream (only its readiness is used; wayland-client reads), so the
//! backend shares the thread with Cap'n Proto without unsafe code (tokio's AsyncFd needs it).

use std::collections::HashMap;
use std::error::Error;
use std::io::ErrorKind;

use tokio::io::Interest;
use tokio::net::UnixStream;
use tokio::sync::{mpsc, oneshot};
use wayland_client::backend::{ObjectId, WaylandError};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_output, wl_registry};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, event_created_child};
use wayland_protocols_wlr::output_management::v1::client::{
    zwlr_output_configuration_head_v1::{self, ZwlrOutputConfigurationHeadV1},
    zwlr_output_configuration_v1::{self, ZwlrOutputConfigurationV1},
    zwlr_output_head_v1::{self, ZwlrOutputHeadV1},
    zwlr_output_manager_v1::{self, ZwlrOutputManagerV1},
    zwlr_output_mode_v1::{self, ZwlrOutputModeV1},
};

use crate::backend::{Applied, BackendEvent, BackendInfo, Command};
use crate::layout::Layout;
use crate::model::{Mode, Output, Transform};

pub const NAME: &str = "wlr";

pub fn info() -> BackendInfo {
    BackendInfo { name: NAME.into(), can_configure: true }
}

/// make, model and serial_number come with version 2
const MIN_VERSION: u32 = 2;
const MAX_VERSION: u32 = 4;

/// A connection to the compositor with the protocol, ready to run
pub struct Session {
    connection: Connection,
    queue: wayland_client::EventQueue<State>,
    state: State,
}

/// Connects; an error means there is no compositor or it does not offer the protocol (KWin)
pub fn connect() -> Result<Session, Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<State>(&connection)?;
    let qh = queue.handle();
    let manager: ZwlrOutputManagerV1 = globals
        .bind(&qh, MIN_VERSION..=MAX_VERSION, ())
        .map_err(|error| format!("the compositor does not offer zwlr_output_manager_v1 ({error})"))?;
    Ok(Session { connection, queue, state: State { manager: Some(manager), ..State::default() } })
}

/// Runs until the connection ends or `events` is closed
pub async fn run(mut session: Session, events: mpsc::UnboundedSender<BackendEvent>, mut commands: mpsc::UnboundedReceiver<Command>) {
    let socket = session.connection.backend().poll_fd().try_clone_to_owned().and_then(|fd| {
        let stream = std::os::unix::net::UnixStream::from(fd);
        stream.set_nonblocking(true)?;
        UnixStream::from_std(stream)
    });
    let socket = match socket {
        Ok(socket) => socket,
        Err(error) => {
            eprintln!("maia-displays-service: watching the compositor connection: {error}");
            return;
        }
    };
    if let Err(error) = serve(&mut session, &socket, &events, &mut commands).await {
        eprintln!("maia-displays-service: the compositor connection ended: {error}");
    }
    // The answers still waited for
    for (_, reply) in session.state.pending.drain() {
        let _ = reply.send(Applied::Unavailable);
    }
}

async fn serve(
    session: &mut Session,
    socket: &UnixStream,
    events: &mpsc::UnboundedSender<BackendEvent>,
    commands: &mut mpsc::UnboundedReceiver<Command>,
) -> Result<(), Box<dyn Error>> {
    let qh = session.queue.handle();
    loop {
        session.queue.dispatch_pending(&mut session.state)?;
        for event in session.state.events.drain(..) {
            if events.send(event).is_err() {
                return Ok(());
            }
        }
        match session.connection.flush() {
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            other => other?,
        }
        // Events already read but not dispatched yet: dispatch them first
        let Some(guard) = session.queue.prepare_read() else { continue };
        tokio::select! {
            ready = socket.readable() => {
                ready?;
                // WouldBlock from the read clears tokio's readiness of the socket (try_io)
                let read = socket.try_io(Interest::READABLE, || match guard.read() {
                    Ok(count) => Ok(count),
                    Err(WaylandError::Io(error)) => Err(error),
                    Err(error) => Err(std::io::Error::other(error.to_string())),
                });
                match read {
                    Ok(_) => {}
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                    Err(error) => return Err(error.into()),
                }
            }
            command = commands.recv() => {
                drop(guard);
                match command {
                    Some(command) => session.state.execute(command, &qh),
                    None => return Ok(()),
                }
            }
        }
    }
}

struct Head {
    proxy: ZwlrOutputHeadV1,
    name: String,
    description: String,
    make: String,
    model: String,
    serial: String,
    physical: (i32, i32),
    modes: Vec<ObjectId>,
    enabled: bool,
    current_mode: Option<ObjectId>,
    position: (i32, i32),
    scale: f64,
    transform: u32,
}

struct ModeData {
    proxy: ZwlrOutputModeV1,
    mode: Mode,
}

#[derive(Default)]
pub struct State {
    manager: Option<ZwlrOutputManagerV1>,
    /// In the order the compositor announced them
    heads: Vec<(ObjectId, Head)>,
    modes: HashMap<ObjectId, ModeData>,
    serial: Option<u32>,
    events: Vec<BackendEvent>,
    pending: HashMap<ObjectId, oneshot::Sender<Applied>>,
}

impl State {
    fn outputs(&self) -> Vec<Output> {
        self.heads
            .iter()
            .map(|(_, h)| {
                let mut o = Output::new(&h.name, &h.make, &h.model, &h.serial);
                o.description = h.description.clone();
                o.physical_width = h.physical.0.max(0) as u32;
                o.physical_height = h.physical.1.max(0) as u32;
                o.modes = h.modes.iter().filter_map(|id| self.modes.get(id)).map(|m| m.mode.clone()).collect();
                o.enabled = h.enabled;
                o.current_mode = h.current_mode.as_ref().and_then(|c| h.modes.iter().position(|id| id == c));
                (o.x, o.y) = h.position;
                o.scale = h.scale;
                o.transform = Transform::from_wayland(h.transform);
                o
            })
            .collect()
    }

    fn execute(&mut self, command: Command, qh: &QueueHandle<State>) {
        match command {
            Command::Apply { layout, test_only, reply } => {
                let (Some(manager), Some(serial)) = (self.manager.as_ref(), self.serial) else {
                    let _ = reply.send(Applied::Unavailable);
                    return;
                };
                let configuration = manager.create_configuration(serial, qh, ());
                self.configure(&configuration, &layout, qh);
                if test_only {
                    configuration.test();
                } else {
                    configuration.apply();
                }
                self.pending.insert(configuration.id(), reply);
            }
        }
    }

    fn configure(&self, configuration: &ZwlrOutputConfigurationV1, layout: &Layout, qh: &QueueHandle<State>) {
        for (_, head) in &self.heads {
            let id = crate::model::identity(&head.make, &head.model, &head.serial, &head.name);
            // A head the layout does not name keeps what it has (every head must be in the configuration)
            let Some(config) = layout.outputs.get(&id) else {
                if head.enabled {
                    configuration.enable_head(&head.proxy, qh, ());
                } else {
                    configuration.disable_head(&head.proxy);
                }
                continue;
            };
            if !config.enabled {
                configuration.disable_head(&head.proxy);
                continue;
            }
            let ch = configuration.enable_head(&head.proxy, qh, ());
            let mode = head.modes.iter().filter_map(|id| self.modes.get(id)).find(|m| {
                m.mode.width == config.width && m.mode.height == config.height && (config.refresh == 0 || m.mode.refresh == config.refresh)
            });
            match mode {
                Some(mode) => ch.set_mode(&mode.proxy),
                None => ch.set_custom_mode(config.width as i32, config.height as i32, config.refresh as i32),
            }
            ch.set_position(config.x, config.y);
            if let Ok(transform) = wl_output::Transform::try_from(config.transform.to_wayland()) {
                ch.set_transform(transform);
            }
            ch.set_scale(config.scale);
        }
    }

    fn head(&mut self, id: &ObjectId) -> Option<&mut Head> {
        self.heads.iter_mut().find(|(i, _)| i == id).map(|(_, h)| h)
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<ZwlrOutputManagerV1, ()> for State {
    fn event(state: &mut Self, _: &ZwlrOutputManagerV1, event: zwlr_output_manager_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            zwlr_output_manager_v1::Event::Head { head } => {
                let id = head.id();
                state.heads.push((
                    id,
                    Head {
                        proxy: head,
                        name: String::new(),
                        description: String::new(),
                        make: String::new(),
                        model: String::new(),
                        serial: String::new(),
                        physical: (0, 0),
                        modes: Vec::new(),
                        enabled: false,
                        current_mode: None,
                        position: (0, 0),
                        scale: 1.0,
                        transform: 0,
                    },
                ));
            }
            zwlr_output_manager_v1::Event::Done { serial } => {
                state.serial = Some(serial);
                let outputs = state.outputs();
                state.events.push(BackendEvent::Outputs(outputs));
            }
            zwlr_output_manager_v1::Event::Finished => {
                state.manager = None;
            }
            _ => {}
        }
    }

    event_created_child!(State, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for State {
    fn event(state: &mut Self, proxy: &ZwlrOutputHeadV1, event: zwlr_output_head_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use zwlr_output_head_v1::Event as E;
        let id = proxy.id();
        if let E::Mode { mode } = event {
            let mode_id = mode.id();
            state.modes.insert(mode_id.clone(), ModeData { proxy: mode, mode: Mode { width: 0, height: 0, refresh: 0, preferred: false } });
            if let Some(head) = state.head(&id) {
                head.modes.push(mode_id);
            }
            return;
        }
        if let E::Finished = event {
            if let Some(index) = state.heads.iter().position(|(i, _)| *i == id) {
                let (_, head) = state.heads.remove(index);
                for mode in head.modes {
                    state.modes.remove(&mode);
                }
                if head.proxy.version() >= 3 {
                    head.proxy.release();
                }
            }
            return;
        }
        let Some(head) = state.head(&id) else { return };
        match event {
            E::Name { name } => head.name = name,
            E::Description { description } => head.description = description,
            E::PhysicalSize { width, height } => head.physical = (width, height),
            E::Enabled { enabled } => {
                head.enabled = enabled != 0;
                // A head turned off has no current mode
                if !head.enabled {
                    head.current_mode = None;
                }
            }
            E::CurrentMode { mode } => head.current_mode = Some(mode.id()),
            E::Position { x, y } => head.position = (x, y),
            E::Transform { transform } => {
                head.transform = match transform {
                    WEnum::Value(t) => u32::from(t),
                    WEnum::Unknown(v) => v,
                }
            }
            E::Scale { scale } => head.scale = scale,
            E::Make { make } => head.make = make,
            E::Model { model } => head.model = model,
            E::SerialNumber { serial_number } => head.serial = serial_number,
            _ => {}
        }
    }

    event_created_child!(State, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for State {
    fn event(state: &mut Self, proxy: &ZwlrOutputModeV1, event: zwlr_output_mode_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let id = proxy.id();
        match event {
            zwlr_output_mode_v1::Event::Finished => {
                state.modes.remove(&id);
                for (_, head) in &mut state.heads {
                    head.modes.retain(|m| *m != id);
                }
                if proxy.version() >= 3 {
                    proxy.release();
                }
            }
            event => {
                let Some(data) = state.modes.get_mut(&id) else { return };
                match event {
                    zwlr_output_mode_v1::Event::Size { width, height } => {
                        data.mode.width = width.max(0) as u32;
                        data.mode.height = height.max(0) as u32;
                    }
                    zwlr_output_mode_v1::Event::Refresh { refresh } => data.mode.refresh = refresh.max(0) as u32,
                    zwlr_output_mode_v1::Event::Preferred => data.mode.preferred = true,
                    _ => {}
                }
            }
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, ()> for State {
    fn event(state: &mut Self, proxy: &ZwlrOutputConfigurationV1, event: zwlr_output_configuration_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let answer = match event {
            zwlr_output_configuration_v1::Event::Succeeded => Applied::Done,
            zwlr_output_configuration_v1::Event::Failed => Applied::Failed("the compositor refused the layout".into()),
            zwlr_output_configuration_v1::Event::Cancelled => Applied::Cancelled,
            _ => return,
        };
        if let Some(reply) = state.pending.remove(&proxy.id()) {
            let _ = reply.send(answer);
        }
        proxy.destroy();
    }
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ()> for State {
    fn event(_: &mut Self, _: &ZwlrOutputConfigurationHeadV1, _: zwlr_output_configuration_head_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
