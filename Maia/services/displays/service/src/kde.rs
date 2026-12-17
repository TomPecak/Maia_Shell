//! Backend for KWin: KDE's own output protocols, the ones of KScreen and Plasma's System Settings.
//!
//! - kde_output_device_v2: a global per screen (one more when a screen is plugged in, one less when
//!   it is unplugged), with its modes and state; `done` ends every batch of changes of a screen;
//! - kde_output_order_v1: the order of the screens for the desktop, the first one being the primary
//!   screen;
//! - kde_output_management_v2: a configuration of every screen (on or off, mode, position, scale,
//!   rotation, priority = the place in that order), applied at once; KWin answers applied or failed.
//!
//! KWin remembers the layouts per set of screens itself (kwinoutputconfig.json) and keeps the order:
//! the service only shows the screens and hands KWin what the user chose (BackendInfo::
//! compositor_remembers). The screens are reported whole once every screen has sent its first
//! `done`, and then after every change, once per dispatch (a change of several screens is one
//! report).

use std::collections::HashMap;
use std::error::Error;

use tokio::sync::{mpsc, oneshot};
use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use crate::kde_protocols::output_device::{
    kde_output_device_mode_v2::{self, KdeOutputDeviceModeV2},
    kde_output_device_v2::{self, KdeOutputDeviceV2},
};
use crate::kde_protocols::output_management::kde_output_configuration_v2::{self, KdeOutputConfigurationV2};
use crate::kde_protocols::output_management::kde_output_management_v2::{self, KdeOutputManagementV2};
use crate::kde_protocols::output_order::kde_output_order_v1::{self, KdeOutputOrderV1};

use crate::backend::{Applied, BackendEvent, BackendInfo, Command};
use crate::layout::{Layout, OutputConfig};
use crate::model::{Mode, Output, Transform, identity};
use crate::wayland::{self, Protocol};

pub const NAME: &str = "kde";

pub fn info() -> BackendInfo {
    BackendInfo { name: NAME.into(), can_configure: true, compositor_remembers: true }
}

const DEVICE: &str = "kde_output_device_v2";
/// `name` (the connector, the key of the order) comes with version 2. At most 20 (KWin 6.6): from
/// 21 on the screens may come through kde_output_device_registry_v2 instead of globals
const DEVICE_VERSIONS: (u32, u32) = (2, 20);
/// set_priority (the order) comes with version 3
const MANAGEMENT_VERSIONS: std::ops::RangeInclusive<u32> = 1..=19;
const PRIORITY_SINCE: u32 = 3;

pub type Session = wayland::Session<State>;

/// Connects; an error means there is no compositor or it is not KWin
pub fn connect() -> Result<Session, Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, queue) = registry_queue_init::<State>(&connection)?;
    let qh = queue.handle();
    let management: KdeOutputManagementV2 = globals
        .bind(&qh, MANAGEMENT_VERSIONS, ())
        .map_err(|error| format!("the compositor does not offer kde_output_management_v2 ({error})"))?;
    // Without it the first screen that is on is the primary one
    let order: Option<KdeOutputOrderV1> = globals.bind(&qh, 1..=1, ()).ok();
    let mut state = State { management: Some(management), order_known: order.is_none(), ..State::default() };
    let registry = globals.registry();
    globals.contents().with_list(|list| {
        for global in list.iter().filter(|g| g.interface == DEVICE) {
            state.bind_device(registry, global.name, global.version, &qh);
        }
    });
    Ok(Session { connection, queue, state })
}

/// Runs until the connection ends or `events` is closed
pub async fn run(session: Session, events: mpsc::UnboundedSender<BackendEvent>, commands: mpsc::UnboundedReceiver<Command>) {
    wayland::run(session, events, commands).await
}

struct Device {
    proxy: KdeOutputDeviceV2,
    /// The registry's name of its global (to know it when it goes)
    global: u32,
    /// Its first `done` came: everything about it is known
    ready: bool,
    name: String,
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

impl Device {
    fn id(&self) -> String {
        identity(&self.make, &self.model, &self.serial, &self.name)
    }
}

struct ModeData {
    proxy: KdeOutputDeviceModeV2,
    mode: Mode,
}

/// A configuration sent, waiting for KWin's answer
struct Pending {
    reply: oneshot::Sender<Applied>,
    /// failure_reason (version 12), before failed
    reason: Option<String>,
}

#[derive(Default)]
pub struct State {
    management: Option<KdeOutputManagementV2>,
    /// In the order KWin announced them
    devices: Vec<(ObjectId, Device)>,
    modes: HashMap<ObjectId, ModeData>,
    /// The connectors in KWin's order; the list being received
    order: Vec<String>,
    order_incoming: Vec<String>,
    order_known: bool,
    /// Something changed since the last report
    dirty: bool,
    pending: HashMap<ObjectId, Pending>,
}

impl Protocol for State {
    fn take_events(&mut self) -> Vec<BackendEvent> {
        if !self.dirty || !self.order_known || self.devices.iter().any(|(_, d)| !d.ready) {
            return Vec::new();
        }
        self.dirty = false;
        let outputs = self.outputs();
        let primary = self
            .order
            .iter()
            .find_map(|name| self.devices.iter().find(|(_, d)| d.name == *name && d.enabled))
            .map(|(_, d)| d.id());
        vec![BackendEvent::Outputs { outputs, primary }]
    }

    fn execute(&mut self, command: Command, qh: &QueueHandle<State>) {
        match command {
            Command::Apply { layout, test_only, reply } => {
                let Some(management) = self.management.as_ref() else {
                    let _ = reply.send(Applied::Unavailable);
                    return;
                };
                let plan = match self.plan(&layout) {
                    Ok(plan) => plan,
                    Err(message) => {
                        let _ = reply.send(Applied::Failed(message));
                        return;
                    }
                };
                // KWin has no test: the layout was checked against the screens (and here, every
                // mode is one the screen offers)
                if test_only {
                    let _ = reply.send(Applied::Done);
                    return;
                }
                let configuration = management.create_configuration(qh, ());
                let priorities = management.version() >= PRIORITY_SINCE;
                for step in &plan {
                    configuration.enable(step.device, i32::from(step.enabled));
                    if let Some((mode, config)) = &step.config {
                        configuration.mode(step.device, mode);
                        configuration.position(step.device, config.x, config.y);
                        configuration.scale(step.device, config.scale);
                        configuration.transform(step.device, config.transform.to_wayland() as i32);
                    }
                    if priorities {
                        configuration.set_priority(step.device, step.priority);
                    }
                }
                configuration.apply();
                self.pending.insert(configuration.id(), Pending { reply, reason: None });
            }
        }
    }

    fn abandon(&mut self) {
        for (_, pending) in self.pending.drain() {
            let _ = pending.reply.send(Applied::Unavailable);
        }
    }
}

/// What a configuration says about a screen
struct Step<'a> {
    device: &'a KdeOutputDeviceV2,
    enabled: bool,
    /// The mode and the rest, for a screen the layout names and turns on
    config: Option<(&'a KdeOutputDeviceModeV2, OutputConfig)>,
    /// 1 the primary screen, then the others left to right; 0 off
    priority: u32,
}

impl State {
    fn bind_device(&mut self, registry: &wl_registry::WlRegistry, global: u32, version: u32, qh: &QueueHandle<State>) {
        if version < DEVICE_VERSIONS.0 {
            eprintln!("maia-displays-service: {DEVICE} version {version} is too old (no connector names)");
            return;
        }
        let proxy: KdeOutputDeviceV2 = registry.bind(global, version.min(DEVICE_VERSIONS.1), qh, ());
        self.devices.push((
            proxy.id(),
            Device {
                proxy,
                global,
                ready: false,
                name: String::new(),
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

    fn outputs(&self) -> Vec<Output> {
        self.devices
            .iter()
            .map(|(_, d)| {
                let mut o = Output::new(&d.name, &d.make, &d.model, &d.serial);
                o.description = format!("{} {} ({})", d.make, d.model, d.name).trim().to_string();
                o.physical_width = d.physical.0.max(0) as u32;
                o.physical_height = d.physical.1.max(0) as u32;
                o.modes = d.modes.iter().filter_map(|id| self.modes.get(id)).map(|m| m.mode.clone()).collect();
                o.enabled = d.enabled;
                // As wlroots reports it: a screen that is off has no current mode
                o.current_mode = d.current_mode.as_ref().filter(|_| d.enabled).and_then(|c| d.modes.iter().position(|id| id == c));
                (o.x, o.y) = d.position;
                o.scale = d.scale;
                o.transform = Transform::from_wayland(d.transform);
                o
            })
            .collect()
    }

    /// The layout as KWin's requests; an error when a screen does not offer the mode asked for
    /// (KWin's protocol has no custom modes)
    fn plan(&self, layout: &Layout) -> Result<Vec<Step<'_>>, String> {
        let mut steps = Vec::new();
        for (_, device) in &self.devices {
            let id = device.id();
            // A screen the layout does not name keeps what it has
            let Some(config) = layout.outputs.get(&id) else {
                steps.push(Step { device: &device.proxy, enabled: device.enabled, config: None, priority: 0 });
                continue;
            };
            if !config.enabled {
                steps.push(Step { device: &device.proxy, enabled: false, config: None, priority: 0 });
                continue;
            }
            let modes = || device.modes.iter().filter_map(|m| self.modes.get(m)).filter(|m| m.mode.width == config.width && m.mode.height == config.height);
            let mode = modes()
                .find(|m| m.mode.refresh == config.refresh)
                .or_else(|| (config.refresh == 0).then(|| modes().max_by_key(|m| (m.mode.preferred, m.mode.refresh))).flatten())
                .ok_or_else(|| format!("{} has no mode {}×{} at {} mHz", device.name, config.width, config.height, config.refresh))?;
            steps.push(Step { device: &device.proxy, enabled: true, config: Some((&mode.proxy, config.clone())), priority: 0 });
        }
        // The order: the primary screen, then the others that are on, left to right
        let mut on: Vec<usize> = (0..steps.len()).filter(|&i| steps[i].enabled).collect();
        let position = |i: usize| {
            let device = &self.devices[i].1;
            let primary = device.id() == layout.primary;
            let (x, y) = steps[i].config.as_ref().map(|(_, c)| (c.x, c.y)).unwrap_or(device.position);
            (!primary, x, y)
        };
        on.sort_by_key(|&i| position(i));
        for (place, i) in on.into_iter().enumerate() {
            steps[i].priority = place as u32 + 1;
        }
        Ok(steps)
    }

    fn device(&mut self, id: &ObjectId) -> Option<&mut Device> {
        self.devices.iter_mut().find(|(i, _)| i == id).map(|(_, d)| d)
    }

    fn remove_device(&mut self, index: usize) {
        let (_, device) = self.devices.remove(index);
        for mode in device.modes {
            self.modes.remove(&mode);
        }
        self.dirty = true;
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(state: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &GlobalListContents, _: &Connection, qh: &QueueHandle<Self>) {
        match event {
            // A screen plugged in
            wl_registry::Event::Global { name, interface, version } if interface == DEVICE => {
                state.bind_device(registry, name, version, qh);
            }
            // Unplugged
            wl_registry::Event::GlobalRemove { name } => {
                if let Some(index) = state.devices.iter().position(|(_, d)| d.global == name) {
                    state.remove_device(index);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<KdeOutputManagementV2, ()> for State {
    fn event(_: &mut Self, _: &KdeOutputManagementV2, _: kde_output_management_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<KdeOutputOrderV1, ()> for State {
    fn event(state: &mut Self, _: &KdeOutputOrderV1, event: kde_output_order_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            kde_output_order_v1::Event::Output { output_name } => state.order_incoming.push(output_name),
            kde_output_order_v1::Event::Done => {
                state.order = std::mem::take(&mut state.order_incoming);
                state.order_known = true;
                state.dirty = true;
            }
        }
    }
}

impl Dispatch<KdeOutputDeviceV2, ()> for State {
    fn event(state: &mut Self, proxy: &KdeOutputDeviceV2, event: kde_output_device_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use kde_output_device_v2::Event as E;
        let id = proxy.id();
        if let E::Mode { mode } = event {
            let mode_id = mode.id();
            state.modes.insert(mode_id.clone(), ModeData { proxy: mode, mode: Mode { width: 0, height: 0, refresh: 0, preferred: false } });
            if let Some(device) = state.device(&id) {
                device.modes.push(mode_id);
            }
            return;
        }
        if let E::Done = event {
            if let Some(device) = state.device(&id) {
                device.ready = true;
                state.dirty = true;
            }
            return;
        }
        let Some(device) = state.device(&id) else { return };
        match event {
            E::Geometry { x, y, physical_width, physical_height, make, model, transform, .. } => {
                device.position = (x, y);
                device.physical = (physical_width, physical_height);
                device.make = make;
                device.model = model;
                device.transform = transform.max(0) as u32;
            }
            E::CurrentMode { mode } => device.current_mode = Some(mode.id()),
            E::Scale { factor } => device.scale = factor,
            E::Enabled { enabled } => device.enabled = enabled != 0,
            E::SerialNumber { serialNumber } => device.serial = serialNumber,
            E::Name { name } => device.name = name,
            _ => {}
        }
    }

    event_created_child!(State, KdeOutputDeviceV2, [
        kde_output_device_v2::EVT_MODE_OPCODE => (KdeOutputDeviceModeV2, ()),
    ]);
}

impl Dispatch<KdeOutputDeviceModeV2, ()> for State {
    fn event(state: &mut Self, proxy: &KdeOutputDeviceModeV2, event: kde_output_device_mode_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let id = proxy.id();
        match event {
            kde_output_device_mode_v2::Event::Removed => {
                state.modes.remove(&id);
                for (_, device) in &mut state.devices {
                    device.modes.retain(|m| *m != id);
                    if device.current_mode.as_ref() == Some(&id) {
                        device.current_mode = None;
                    }
                }
            }
            event => {
                let Some(data) = state.modes.get_mut(&id) else { return };
                match event {
                    kde_output_device_mode_v2::Event::Size { width, height } => {
                        data.mode.width = width.max(0) as u32;
                        data.mode.height = height.max(0) as u32;
                    }
                    kde_output_device_mode_v2::Event::Refresh { refresh } => data.mode.refresh = refresh.max(0) as u32,
                    kde_output_device_mode_v2::Event::Preferred => data.mode.preferred = true,
                    _ => {}
                }
            }
        }
    }
}

impl Dispatch<KdeOutputConfigurationV2, ()> for State {
    fn event(state: &mut Self, proxy: &KdeOutputConfigurationV2, event: kde_output_configuration_v2::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        let id = proxy.id();
        let answer = match event {
            kde_output_configuration_v2::Event::FailureReason { reason } => {
                if let Some(pending) = state.pending.get_mut(&id) {
                    pending.reason = Some(reason);
                }
                return;
            }
            kde_output_configuration_v2::Event::Applied => Applied::Done,
            kde_output_configuration_v2::Event::Failed => {
                let reason = state.pending.get_mut(&id).and_then(|p| p.reason.take());
                Applied::Failed(reason.unwrap_or_else(|| "KWin refused the layout".into()))
            }
        };
        if let Some(pending) = state.pending.remove(&id) {
            let _ = pending.reply.send(answer);
        }
        proxy.destroy();
    }
}

