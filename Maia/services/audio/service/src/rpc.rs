//! The service: the sound server's side (`Hub::run`: connect, load everything, follow its events,
//! connect again when it comes back) and the Cap'n Proto side (contract ../contract/audio.capnp).
//!
//! Every listener gets the whole state after a change; changes that come together (a volume being
//! dragged, a device with its card) are sent once, after the event loop's turn. Requests that change
//! something are done one after the other, in the order they came (a volume set, then
//! over-amplification turned off: that volume is the one brought back to 100 %).
//!
//! Headphones plugged into a jack take the sound, as on Windows and as PulseAudio did: the jack's
//! port is chosen as a user would choose it (its card switched to a profile with it when needed,
//! then the default). WirePlumber does not do it when the user once chose the speakers' profile
//! (it keeps a profile the user chose while it is available), and on laptops whose speakers and
//! headphones are in two profiles (Intel SOF) that is what the speakers are. Pulled out, the sound
//! goes back to where it was before (else to the card's own speakers): WirePlumber would keep the
//! headphones' profile while a monitor's HDMI port in it is in use, and take the monitor. Only the
//! plugging in and out count: headphones already there at the start stay as they are, and a device
//! the user chose afterwards is not taken back. Nothing else plugged in (a monitor, a USB or
//! Bluetooth device) takes the sound.
//!
//! WirePlumber pauses media players (MPRIS) whose output goes away, and a card switching profiles
//! takes its outputs away: a video in a browser would stop each time headphones go in or out. On
//! PipeWire the service turns that off for the session (`wpctl settings linking.pause-playback
//! false`, not saved): the sound moves to the new device and goes on, as on Windows.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};
use std::time::Duration;

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use tokio::sync::mpsc;
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::audio::{Audio, Target};
use crate::audio_capnp::{self as a, audio_service, listener, subscription};
use crate::model::{self, DeviceKind};
use crate::pulse::{Connection, Event, Facility, PulseError};
use crate::store::Store;

pub struct Hub {
    audio: Audio,
    /// Held by each request that changes something, for its whole length (fair: in order)
    order: std::sync::Arc<tokio::sync::Mutex<()>>,
    store: Store,
    connection: Option<Connection>,
    listeners: Vec<(u64, listener::Client)>,
    next_listener: u64,
    notify_scheduled: bool,
    /// Ports of another profile chosen as the default (by a user, or a jack plugged in): their
    /// card is switching; each device is made the default once the server tells of it
    pending_defaults: Vec<PendingDefault>,
    /// The jacks plugged in and pulled out during the current batch of events (port ids)
    plugged: Vec<String>,
    unplugged: Vec<String>,
    /// Headphones that took the sound: where it goes back to when they are pulled out
    taken: Vec<Taken>,
}

#[derive(Clone, Debug)]
struct Taken {
    jack: String,
    output: bool,
    /// The default before (Audio::default_choice)
    previous: String,
}

/// The default output and input when a batch of events began (Audio::default_choice)
type Defaults = [Option<String>; 2];

fn direction_index(output: bool) -> usize {
    if output { 0 } else { 1 }
}

#[derive(Clone, Debug, PartialEq)]
struct PendingDefault {
    card: u32,
    port: String,
    output: bool,
}

pub type HubRef = Rc<RefCell<Hub>>;

/// What a request did, for its Result
type Outcome = Result<(), (a::ErrorCode, String)>;

fn failed(error: PulseError) -> (a::ErrorCode, String) {
    match error {
        PulseError::Closed => (a::ErrorCode::Unavailable, error.to_string()),
        PulseError::Server(_) => (a::ErrorCode::Failed, error.to_string()),
    }
}

fn not_found(what: String) -> (a::ErrorCode, String) {
    (a::ErrorCode::NotFound, what)
}

impl Hub {
    pub fn new(store: Store) -> HubRef {
        let audio = Audio::new(store.settings.over_amplification);
        Rc::new(RefCell::new(Hub {
            audio,
            order: std::sync::Arc::new(tokio::sync::Mutex::new(())),
            store,
            connection: None,
            listeners: Vec::new(),
            next_listener: 0,
            notify_scheduled: false,
            pending_defaults: Vec::new(),
            plugged: Vec::new(),
            unplugged: Vec::new(),
            taken: Vec::new(),
        }))
    }

    pub fn audio(&self) -> &Audio {
        &self.audio
    }

    /// The sound server, for as long as the service runs: connected, followed, and connected
    /// again when it comes back (a second, then up to ten between tries)
    pub async fn run(hub: HubRef) {
        let mut wait = Duration::from_secs(1);
        let mut reported = false;
        loop {
            match Connection::connect("Maia audio service").await {
                Ok((connection, events)) => {
                    eprintln!("maia-audio-service: connected to the sound server");
                    wait = Duration::from_secs(1);
                    reported = false;
                    hub.borrow_mut().connection = Some(connection.clone());
                    if let Err(error) = Self::follow(&hub, &connection, events).await {
                        eprintln!("maia-audio-service: {error}");
                    }
                    let mut this = hub.borrow_mut();
                    this.connection = None;
                    this.audio.clear();
                    drop(this);
                    drop(connection);
                    Self::changed(&hub);
                    eprintln!("maia-audio-service: the sound server is gone");
                }
                Err(error) => {
                    if !reported {
                        eprintln!("maia-audio-service: no sound server ({error}); trying again");
                        reported = true;
                    }
                }
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(Duration::from_secs(10));
        }
    }

    /// Everything once, then every change, until the connection ends
    async fn follow(hub: &HubRef, c: &Connection, mut events: mpsc::UnboundedReceiver<Event>) -> Result<(), PulseError> {
        let server = c.server().await?;
        let cards = c.cards().await?;
        let sinks = c.sinks().await?;
        let sources = c.sources().await?;
        let streams = c.streams().await?;
        {
            let mut this = hub.borrow_mut();
            this.audio.set_server(&server);
            for card in cards {
                this.audio.set_card(card);
            }
            sinks.into_iter().for_each(|i| this.audio.set_sink(i));
            sources.into_iter().for_each(|i| this.audio.set_source(i));
            streams.into_iter().for_each(|i| this.audio.set_stream(i));
            eprintln!(
                "maia-audio-service: {}; output {:?}, input {:?}",
                this.audio.server,
                this.audio.default_choice(true).unwrap_or_default(),
                this.audio.default_choice(false).unwrap_or_default()
            );
        }
        Self::changed(hub);
        if server.name.contains("PipeWire") {
            tokio::task::spawn_local(keep_playing_on_device_changes());
        }

        while let Some(first) = events.recv().await {
            // Every event already waiting, each object once (its last event counts)
            let mut batch = vec![first];
            while let Ok(event) = events.try_recv() {
                batch.push(event);
            }
            if batch.contains(&Event::Gone) {
                return Ok(());
            }
            let before: Defaults = {
                let this = hub.borrow();
                [this.audio.default_choice(true), this.audio.default_choice(false)]
            };
            let mut seen = BTreeSet::new();
            for event in batch.into_iter().rev() {
                if let Event::Changed { facility, index, removed } = event
                    && seen.insert((facility, index))
                {
                    Self::refresh(hub, c, facility, index, removed).await?;
                }
            }
            Self::settle_pending_defaults(hub, c);
            {
                let this = hub.borrow();
                for (output, was) in [true, false].into_iter().zip(&before) {
                    let now = this.audio.default_choice(output);
                    if now != *was {
                        let what = if output { "output" } else { "input" };
                        eprintln!("maia-audio-service: default {what} {:?}", now.unwrap_or_default());
                    }
                }
            }
            Self::take_jacks(hub, before);
            Self::changed(hub);
        }
        Ok(())
    }

    /// Jacks plugged in and pulled out: handled in their turn, after the requests before them
    fn take_jacks(hub: &HubRef, before: Defaults) {
        let (plugged, unplugged) = {
            let mut this = hub.borrow_mut();
            (std::mem::take(&mut this.plugged), std::mem::take(&mut this.unplugged))
        };
        if plugged.is_empty() && unplugged.is_empty() {
            return;
        }
        let hub = hub.clone();
        tokio::task::spawn_local(async move {
            let _turn = Self::turn(&hub).await;
            for id in unplugged {
                Self::jack_pulled_out(&hub, &id, &before).await;
            }
            for id in plugged {
                Self::jack_plugged_in(&hub, &id, &before).await;
            }
        });
    }

    /// Headphones plugged in: chosen; what was the default is remembered for when they go
    async fn jack_plugged_in(hub: &HubRef, id: &str, before: &Defaults) {
        let Some(output) = hub.borrow().audio.port(id).map(|(_, port)| port.output) else { return };
        let previous = before[direction_index(output)].clone().filter(|previous| previous != id);
        eprintln!("maia-audio-service: plugged in: {id} (the default was {:?})", previous.as_deref().unwrap_or(""));
        {
            let mut this = hub.borrow_mut();
            this.taken.retain(|t| t.jack != id);
            if let Some(previous) = previous {
                this.taken.push(Taken { jack: id.to_string(), output, previous });
            }
        }
        if let Err((_, message)) = Self::choose_port(hub, id).await {
            eprintln!("maia-audio-service: {id} plugged in, not chosen: {message}");
        }
    }

    /// Headphones pulled out: when they had the sound, it goes back to where it was before they
    /// took it (else to the card's own speakers), not to whatever WirePlumber finds
    async fn jack_pulled_out(hub: &HubRef, id: &str, before: &Defaults) {
        let Some((card, output)) = hub.borrow().audio.port(id).map(|(card, port)| (card.name.clone(), port.output)) else { return };
        let taken = {
            let mut this = hub.borrow_mut();
            this.taken.iter().position(|t| t.jack == id).map(|i| this.taken.remove(i))
        };
        let in_use = before[direction_index(output)].as_deref() == Some(id);
        if taken.is_none() && !in_use {
            eprintln!("maia-audio-service: pulled out: {id} (not in use)");
            return;
        }
        let target = {
            let this = hub.borrow();
            taken.map(|t| t.previous).filter(|previous| this.audio.can_choose(previous)).or_else(|| this.audio.built_in_port(&card, output))
        };
        eprintln!("maia-audio-service: pulled out: {id}, back to {:?}", target.as_deref().unwrap_or(""));
        if let Some(target) = target
            && let Err((_, message)) = Self::choose(hub, &target).await
        {
            eprintln!("maia-audio-service: {target} not chosen: {message}");
        }
    }

    /// One object as the server has it now (gone: dropped)
    async fn refresh(hub: &HubRef, c: &Connection, facility: Facility, index: u32, removed: bool) -> Result<(), PulseError> {
        match facility {
            Facility::Server => {
                let server = c.server().await?;
                hub.borrow_mut().audio.set_server(&server);
            }
            Facility::Sink => {
                let info = if removed { None } else { c.sink(index).await? };
                let mut this = hub.borrow_mut();
                match info {
                    Some(info) => this.audio.set_sink(info),
                    None => this.audio.remove_sink(index),
                }
            }
            Facility::Source => {
                let info = if removed { None } else { c.source(index).await? };
                let mut this = hub.borrow_mut();
                match info {
                    Some(info) => this.audio.set_source(info),
                    None => this.audio.remove_source(index),
                }
            }
            Facility::Stream => {
                let info = if removed { None } else { c.stream(index).await? };
                let mut this = hub.borrow_mut();
                match info {
                    Some(info) => this.audio.set_stream(info),
                    None => this.audio.remove_stream(index),
                }
            }
            Facility::Card => {
                let info = if removed { None } else { c.card(index).await? };
                let mut this = hub.borrow_mut();
                match info {
                    Some(info) => {
                        let name = info.name.clone();
                        let events = this.audio.set_card(info);
                        for change in &events.changes {
                            eprintln!("maia-audio-service: {name}: {change}");
                        }
                        this.plugged.extend(events.plugged);
                        this.unplugged.extend(events.unplugged);
                    }
                    None => this.audio.remove_card(index),
                }
            }
        }
        Ok(())
    }

    /// The state changed: every listener gets it, once per turn of the event loop
    pub fn changed(hub: &HubRef) {
        if std::mem::replace(&mut hub.borrow_mut().notify_scheduled, true) {
            return;
        }
        let hub = hub.clone();
        tokio::task::spawn_local(async move {
            tokio::task::yield_now().await;
            hub.borrow_mut().notify_scheduled = false;
            let this = hub.borrow();
            for (_, listener) in &this.listeners {
                let mut request = listener.changed_request();
                write_state(request.get().init_state(), &this.audio);
                tokio::task::spawn_local(async move {
                    let _ = request.send().promise.await;
                });
            }
        });
    }

    fn add_listener(hub: &HubRef, listener: listener::Client) -> u64 {
        let mut this = hub.borrow_mut();
        let id = this.next_listener;
        this.next_listener += 1;
        let mut request = listener.changed_request();
        write_state(request.get().init_state(), &this.audio);
        tokio::task::spawn_local(async move {
            let _ = request.send().promise.await;
        });
        this.listeners.push((id, listener));
        id
    }

    /// The turn of a request that changes something: after the ones that came before it
    pub async fn turn(hub: &HubRef) -> tokio::sync::OwnedMutexGuard<()> {
        let order = hub.borrow().order.clone();
        order.lock_owned().await
    }

    fn connection(hub: &HubRef) -> Result<Connection, (a::ErrorCode, String)> {
        hub.borrow().connection.clone().ok_or((a::ErrorCode::Unavailable, "no sound server".into()))
    }

    /// Another output (or input) chosen: a port still switching is not made the default after it
    fn forget_pending_default(hub: &HubRef, output: bool) {
        hub.borrow_mut().pending_defaults.retain(|p| p.output != output);
    }

    /// The devices pending ports became (their card switched): the defaults now
    fn settle_pending_defaults(hub: &HubRef, c: &Connection) {
        let settled: Vec<(String, bool)> = {
            let mut this = hub.borrow_mut();
            let this = &mut *this;
            let audio = &this.audio;
            let mut settled = Vec::new();
            this.pending_defaults.retain(|pending| match audio.device_with_port(pending.card, &pending.port, pending.output) {
                Some(device) if device.active_port.as_deref() == Some(pending.port.as_str()) => {
                    settled.push((device.name.clone(), pending.output));
                    false
                }
                _ => true,
            });
            settled
        };
        for (name, output) in settled {
            let c = c.clone();
            tokio::task::spawn_local(async move {
                let done = if output { c.set_default_sink(&name).await } else { c.set_default_source(&name).await };
                if let Err(error) = done {
                    eprintln!("maia-audio-service: {name} as the default: {error}");
                }
            });
        }
    }

    /// A card's port chosen: the device of the current profile that has it (its port switched to
    /// it), else the card switched to a profile with it (the device becomes the default when the
    /// server tells of it)
    async fn choose_port(hub: &HubRef, id: &str) -> Outcome {
        enum Plan {
            Device { output: bool, index: u32, name: String, port: Option<String> },
            Profile { card: u32, profile: String, pending: PendingDefault },
        }
        let plan = {
            let this = hub.borrow();
            let (card, port) = this.audio.port(id).ok_or_else(|| not_found(format!("no port {id}")))?;
            match this.audio.device_with_port(card.index, &port.name, port.output) {
                Some(device) => Plan::Device {
                    output: port.output,
                    index: device.index,
                    name: device.name.clone(),
                    port: (device.active_port.as_deref() != Some(port.name.as_str())).then(|| port.name.clone()),
                },
                None => Plan::Profile {
                    card: card.index,
                    profile: Audio::best_profile(card, port).ok_or_else(|| not_found(format!("no profile with {id}")))?,
                    pending: PendingDefault { card: card.index, port: port.name.clone(), output: port.output },
                },
            }
        };
        let c = Self::connection(hub)?;
        match plan {
            Plan::Device { output, index, name, port } => {
                Self::forget_pending_default(hub, output);
                if let Some(port) = port {
                    if output { c.set_sink_port(index, &port).await } else { c.set_source_port(index, &port).await }.map_err(failed)?;
                }
                if output { c.set_default_sink(&name).await } else { c.set_default_source(&name).await }.map_err(failed)
            }
            Plan::Profile { card, profile, pending } => {
                {
                    // The latest choice of an output (or an input) wins
                    Self::forget_pending_default(hub, pending.output);
                    hub.borrow_mut().pending_defaults.push(pending);
                }
                c.set_card_profile(card, &profile).await.map_err(failed)?;
                Self::settle_pending_defaults(hub, &c);
                Ok(())
            }
        }
    }

    /// A user's choice of the default: headphones pulled out later do not take it back
    pub async fn set_default(hub: &HubRef, id: &str) -> Outcome {
        let output = {
            let this = hub.borrow();
            match this.audio.port(id) {
                Some((_, port)) => Some(port.output),
                None => match this.audio.device(id) {
                    Some(Target::Output(_)) => Some(true),
                    Some(Target::Input(_)) => Some(false),
                    None => None,
                },
            }
        };
        if let Some(output) = output {
            hub.borrow_mut().taken.retain(|t| t.output != output);
        }
        Self::choose(hub, id).await
    }

    /// A device or a card's port as the default
    async fn choose(hub: &HubRef, id: &str) -> Outcome {
        if model::parse_port_id(id).is_some() {
            return Self::choose_port(hub, id).await;
        }
        let output = match hub.borrow().audio.device(id) {
            Some(Target::Output(_)) => true,
            Some(Target::Input(_)) => false,
            None => return Err(not_found(format!("no device {id}"))),
        };
        let c = Self::connection(hub)?;
        Self::forget_pending_default(hub, output);
        if output { c.set_default_sink(id).await } else { c.set_default_source(id).await }.map_err(failed)
    }

    pub async fn set_volume(hub: &HubRef, id: &str, volume: f32) -> Outcome {
        if !volume.is_finite() || volume < 0.0 {
            return Err((a::ErrorCode::InvalidArgument, format!("volume {volume}")));
        }
        let (output, index, values) = {
            let this = hub.borrow();
            let volume = volume.min(this.audio.max_volume());
            match this.audio.device(id) {
                Some(Target::Output(s)) => (true, s.index, model::scaled(&s.volume, volume)),
                Some(Target::Input(s)) => (false, s.index, model::scaled(&s.volume, volume)),
                None => return Err(not_found(format!("no device {id}"))),
            }
        };
        let c = Self::connection(hub)?;
        if output { c.set_sink_volume(index, &values).await } else { c.set_source_volume(index, &values).await }.map_err(failed)?;
        // Taken: known at once (its event follows), so a request after this one sees it
        let mut this = hub.borrow_mut();
        if output { this.audio.took_sink_volume(index, values) } else { this.audio.took_source_volume(index, values) }
        Ok(())
    }

    pub async fn set_muted(hub: &HubRef, id: &str, muted: bool) -> Outcome {
        let (output, index) = match hub.borrow().audio.device(id) {
            Some(Target::Output(s)) => (true, s.index),
            Some(Target::Input(s)) => (false, s.index),
            None => return Err(not_found(format!("no device {id}"))),
        };
        let c = Self::connection(hub)?;
        if output { c.set_sink_mute(index, muted).await } else { c.set_source_mute(index, muted).await }.map_err(failed)
    }

    /// The default output a step up or down (raised: unmuted); its new volume
    pub async fn step_volume(hub: &HubRef, steps: i8) -> Result<f32, (a::ErrorCode, String)> {
        let (id, volume, muted) = {
            let this = hub.borrow();
            let sink = this.audio.default_output().ok_or_else(|| not_found("no default output".to_string()))?;
            (sink.name.clone(), this.audio.stepped(steps).unwrap_or(0.0), sink.muted)
        };
        Self::set_volume(hub, &id, volume).await?;
        if steps > 0 && muted {
            Self::set_muted(hub, &id, false).await?;
        }
        Ok(volume)
    }

    pub async fn set_stream_volume(hub: &HubRef, id: u32, volume: f32) -> Outcome {
        if !volume.is_finite() || volume < 0.0 {
            return Err((a::ErrorCode::InvalidArgument, format!("volume {volume}")));
        }
        let values = {
            let this = hub.borrow();
            let stream = this.audio.stream(id).ok_or_else(|| not_found(format!("no stream {id}")))?;
            model::scaled(&stream.volume, volume.min(this.audio.max_volume()))
        };
        Self::connection(hub)?.set_stream_volume(id, &values).await.map_err(failed)?;
        hub.borrow_mut().audio.took_stream_volume(id, values);
        Ok(())
    }

    pub async fn set_stream_muted(hub: &HubRef, id: u32, muted: bool) -> Outcome {
        if hub.borrow().audio.stream(id).is_none() {
            return Err(not_found(format!("no stream {id}")));
        }
        Self::connection(hub)?.set_stream_mute(id, muted).await.map_err(failed)
    }

    pub async fn move_stream(hub: &HubRef, id: u32, device: &str) -> Outcome {
        let sink = {
            let this = hub.borrow();
            if this.audio.stream(id).is_none() {
                return Err(not_found(format!("no stream {id}")));
            }
            let Some(Target::Output(sink)) = this.audio.device(device) else {
                return Err(not_found(format!("no output {device}")));
            };
            sink.index
        };
        Self::connection(hub)?.move_stream(id, sink).await.map_err(failed)
    }

    pub async fn set_profile(hub: &HubRef, card: &str, profile: &str) -> Outcome {
        let index = {
            let this = hub.borrow();
            let info = this.audio.card(card).ok_or_else(|| not_found(format!("no card {card}")))?;
            if !info.profiles.iter().any(|p| p.name == profile) {
                return Err((a::ErrorCode::InvalidArgument, format!("{card} has no profile {profile}")));
            }
            info.index
        };
        Self::connection(hub)?.set_card_profile(index, profile).await.map_err(failed)
    }

    /// Louder than 100 % allowed or not; not: every volume over 100 % back to 100 %
    pub async fn set_over_amplification(hub: &HubRef, enabled: bool) -> Outcome {
        let (devices, streams) = {
            let mut this = hub.borrow_mut();
            this.audio.over_amplification = enabled;
            this.store.settings.over_amplification = enabled;
            this.store.save();
            if enabled { (Vec::new(), Vec::new()) } else { this.audio.too_loud() }
        };
        Self::changed(hub);
        for id in devices {
            Self::set_volume(hub, &id, 1.0).await?;
        }
        for id in streams {
            Self::set_stream_volume(hub, id, 1.0).await?;
        }
        Ok(())
    }
}

fn kind_to(kind: DeviceKind) -> a::DeviceKind {
    match kind {
        DeviceKind::Speakers => a::DeviceKind::Speakers,
        DeviceKind::Headphones => a::DeviceKind::Headphones,
        DeviceKind::Headset => a::DeviceKind::Headset,
        DeviceKind::Hdmi => a::DeviceKind::Hdmi,
        DeviceKind::Usb => a::DeviceKind::Usb,
        DeviceKind::Bluetooth => a::DeviceKind::Bluetooth,
        DeviceKind::Microphone => a::DeviceKind::Microphone,
        DeviceKind::LineIn => a::DeviceKind::LineIn,
        DeviceKind::Other => a::DeviceKind::Other,
    }
}

fn write_devices(mut list: capnp::struct_list::Builder<a::device::Owned>, devices: &[model::Device]) {
    for (i, d) in devices.iter().enumerate() {
        let mut b = list.reborrow().get(i as u32);
        b.set_id(&d.id);
        b.set_name(&d.name);
        b.set_origin(&d.origin);
        b.set_kind(kind_to(d.kind));
        b.set_available(d.available);
        b.set_volume(d.volume);
        b.set_muted(d.muted);
        b.set_is_default(d.is_default);
        b.set_card(&d.card);
        b.set_active(d.active);
        let mut profiles = b.init_profiles(d.profiles.len() as u32);
        for (j, profile) in d.profiles.iter().enumerate() {
            profiles.set(j as u32, profile);
        }
    }
}

/// WirePlumber's own pausing of media players whose output goes away, off for the session (see
/// the top). wpctl: $MAIA_AUDIO_WPCTL (empty: never), else `wpctl` unless the sound server is one
/// named by $PULSE_SERVER (not the session's: a test's)
async fn keep_playing_on_device_changes() {
    let wpctl = match std::env::var("MAIA_AUDIO_WPCTL") {
        Ok(path) if path.is_empty() => return,
        Ok(path) => path,
        Err(_) if std::env::var_os("PULSE_SERVER").is_some() => return,
        Err(_) => "wpctl".to_string(),
    };
    let done = tokio::process::Command::new(&wpctl)
        .args(["settings", "linking.pause-playback", "false"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .status()
        .await;
    match done {
        Ok(status) if status.success() => eprintln!("maia-audio-service: media players are not paused when an output goes away"),
        Ok(status) => eprintln!("maia-audio-service: {wpctl} settings linking.pause-playback false: {status}"),
        Err(error) => eprintln!("maia-audio-service: {wpctl}: {error}"),
    }
}

pub fn write_state(mut b: a::state::Builder, audio: &Audio) {
    b.set_available(audio.available);
    b.set_server(&audio.server);
    b.set_max_volume(audio.max_volume());
    b.set_over_amplification(audio.over_amplification);
    let outputs = audio.outputs();
    write_devices(b.reborrow().init_outputs(outputs.len() as u32), &outputs);
    let inputs = audio.inputs();
    write_devices(b.reborrow().init_inputs(inputs.len() as u32), &inputs);
    let streams = audio.streams();
    let mut list = b.reborrow().init_streams(streams.len() as u32);
    for (i, s) in streams.iter().enumerate() {
        let mut sb = list.reborrow().get(i as u32);
        sb.set_id(s.id);
        sb.set_app_name(&s.app_name);
        sb.set_app_id(&s.app_id);
        sb.set_icon_name(&s.icon_name);
        sb.set_binary(&s.binary);
        sb.set_title(&s.title);
        sb.set_device(&s.device);
        sb.set_volume(s.volume);
        sb.set_muted(s.muted);
        sb.set_paused(s.paused);
    }
    let cards = audio.cards();
    let mut list = b.init_cards(cards.len() as u32);
    for (i, c) in cards.iter().enumerate() {
        let mut cb = list.reborrow().get(i as u32);
        cb.set_name(&c.name);
        cb.set_description(&c.description);
        cb.set_active_profile(&c.active_profile);
        let mut profiles = cb.init_profiles(c.profiles.len() as u32);
        for (j, p) in c.profiles.iter().enumerate() {
            let mut pb = profiles.reborrow().get(j as u32);
            pb.set_name(&p.name);
            pb.set_description(&p.description);
            pb.set_available(p.available);
        }
    }
}

fn set_result(mut b: a::result::Builder, outcome: Outcome) {
    match outcome {
        Ok(()) => b.set_error(a::ErrorCode::None),
        Err((code, message)) => {
            b.set_error(code);
            b.set_message(&message);
        }
    }
}

struct SubscriptionImpl {
    hub: Weak<RefCell<Hub>>,
    id: u64,
}

impl Drop for SubscriptionImpl {
    fn drop(&mut self) {
        if let Some(hub) = self.hub.upgrade() {
            hub.borrow_mut().listeners.retain(|(i, _)| *i != self.id);
        }
    }
}

impl subscription::Server for SubscriptionImpl {}

pub struct AudioService {
    hub: HubRef,
}

impl AudioService {
    pub fn client(hub: HubRef) -> audio_service::Client {
        capnp_rpc::new_client(AudioService { hub })
    }
}

impl audio_service::Server for AudioService {
    async fn info(self: Rc<Self>, _: audio_service::InfoParams, mut results: audio_service::InfoResults) -> Result<(), capnp::Error> {
        results.get().set_service_version(env!("CARGO_PKG_VERSION"));
        Ok(())
    }

    async fn watch(self: Rc<Self>, params: audio_service::WatchParams, mut results: audio_service::WatchResults) -> Result<(), capnp::Error> {
        let listener = params.get()?.get_listener()?;
        let id = Hub::add_listener(&self.hub, listener);
        results.get().set_subscription(capnp_rpc::new_client(SubscriptionImpl { hub: Rc::downgrade(&self.hub), id }));
        Ok(())
    }

    async fn set_default(self: Rc<Self>, params: audio_service::SetDefaultParams, mut results: audio_service::SetDefaultResults) -> Result<(), capnp::Error> {
        let id = params.get()?.get_id()?.to_string()?;
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::set_default(&self.hub, &id).await);
        Ok(())
    }

    async fn set_volume(self: Rc<Self>, params: audio_service::SetVolumeParams, mut results: audio_service::SetVolumeResults) -> Result<(), capnp::Error> {
        let p = params.get()?;
        let id = p.get_id()?.to_string()?;
        let volume = p.get_volume();
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::set_volume(&self.hub, &id, volume).await);
        Ok(())
    }

    async fn set_muted(self: Rc<Self>, params: audio_service::SetMutedParams, mut results: audio_service::SetMutedResults) -> Result<(), capnp::Error> {
        let p = params.get()?;
        let id = p.get_id()?.to_string()?;
        let muted = p.get_muted();
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::set_muted(&self.hub, &id, muted).await);
        Ok(())
    }

    async fn step_volume(self: Rc<Self>, params: audio_service::StepVolumeParams, mut results: audio_service::StepVolumeResults) -> Result<(), capnp::Error> {
        let steps = params.get()?.get_steps();
        let _turn = Hub::turn(&self.hub).await;
        let outcome = Hub::step_volume(&self.hub, steps).await;
        let mut b = results.get();
        if let Ok(volume) = outcome {
            b.set_volume(volume);
        }
        set_result(b.init_result(), outcome.map(|_| ()));
        Ok(())
    }

    async fn set_stream_volume(self: Rc<Self>, params: audio_service::SetStreamVolumeParams, mut results: audio_service::SetStreamVolumeResults) -> Result<(), capnp::Error> {
        let (id, volume) = (params.get()?.get_id(), params.get()?.get_volume());
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::set_stream_volume(&self.hub, id, volume).await);
        Ok(())
    }

    async fn set_stream_muted(self: Rc<Self>, params: audio_service::SetStreamMutedParams, mut results: audio_service::SetStreamMutedResults) -> Result<(), capnp::Error> {
        let (id, muted) = (params.get()?.get_id(), params.get()?.get_muted());
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::set_stream_muted(&self.hub, id, muted).await);
        Ok(())
    }

    async fn move_stream(self: Rc<Self>, params: audio_service::MoveStreamParams, mut results: audio_service::MoveStreamResults) -> Result<(), capnp::Error> {
        let p = params.get()?;
        let (id, device) = (p.get_id(), p.get_device()?.to_string()?);
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::move_stream(&self.hub, id, &device).await);
        Ok(())
    }

    async fn set_profile(self: Rc<Self>, params: audio_service::SetProfileParams, mut results: audio_service::SetProfileResults) -> Result<(), capnp::Error> {
        let p = params.get()?;
        let card = p.get_card()?.to_string()?;
        let profile = p.get_profile()?.to_string()?;
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::set_profile(&self.hub, &card, &profile).await);
        Ok(())
    }

    async fn set_over_amplification(
        self: Rc<Self>,
        params: audio_service::SetOverAmplificationParams,
        mut results: audio_service::SetOverAmplificationResults,
    ) -> Result<(), capnp::Error> {
        let enabled = params.get()?.get_enabled();
        let _turn = Hub::turn(&self.hub).await;
        set_result(results.get().init_result(), Hub::set_over_amplification(&self.hub, enabled).await);
        Ok(())
    }
}

pub fn serve(stream: tokio::net::UnixStream, service: audio_service::Client) {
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
            eprintln!("maia-audio-service: connection ended: {error}");
        }
    });
}
