//! A connection to the sound server through libpulse (the PulseAudio client library GNOME, KDE and
//! nearly every application use; pipewire-pulse or PulseAudio on the other side), with the
//! libpulse-binding crate: no unsafe code here.
//!
//! libpulse runs its own event loop in a thread of its own (the threaded main loop); its callbacks
//! run there and only send owned copies (model.rs) through channels. This thread owns the context
//! and the loop: a request takes the loop's lock just to start an operation (microseconds; the
//! loop holds it only while it runs a callback), then awaits its answer.
//!
//! ```text
//!   tokio thread                         libpulse thread
//!   request() ─ lock, start, unlock ──►  protocol
//!   await ◄──────────── oneshot ───────  callback: the answer, copied
//!   events ◄─────────── channel ───────  subscription and state callbacks
//! ```

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use libpulse_binding as pa;
use pa::callbacks::ListResult;
use pa::context::subscribe::{Facility as PaFacility, InterestMaskSet, Operation as PaOperation};
use pa::context::{Context, FlagSet, State};
use pa::mainloop::threaded::Mainloop;
use pa::proplist::Proplist;
use pa::volume::{ChannelVolumes, Volume};
use tokio::sync::{mpsc, oneshot, watch};

use crate::model::{Availability, CardPort, Port, Profile, Props, RawCard, RawDevice, RawServer, RawStream};

#[derive(Debug, Clone, PartialEq)]
pub enum PulseError {
    /// The server refused, or the object is gone (its words, for logs)
    Server(String),
    /// The connection is gone, or could not be made
    Closed,
}

impl fmt::Display for PulseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PulseError::Server(message) => write!(f, "the sound server refused: {message}"),
            PulseError::Closed => write!(f, "the sound server connection is gone"),
        }
    }
}

impl std::error::Error for PulseError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Facility {
    Sink,
    Source,
    Stream,
    Card,
    Server,
}

/// A change the server tells of
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Changed { facility: Facility, index: u32, removed: bool },
    /// The connection is gone
    Gone,
}

/// The properties model.rs reads
const PROPS: &[&str] = &[
    "device.bus",
    "device.form_factor",
    "device.icon_name",
    "device.product.name",
    "device.description",
    "application.name",
    "application.id",
    "application.icon_name",
    "application.process.binary",
    "media.name",
    "media.role",
];

fn props(list: &Proplist) -> Props {
    PROPS.iter().filter_map(|key| list.get_str(key).map(|value| (key.to_string(), value))).collect()
}

fn text(value: &Option<std::borrow::Cow<'_, str>>) -> String {
    value.as_deref().unwrap_or_default().to_string()
}

fn volume(volume: &ChannelVolumes) -> Vec<u32> {
    volume.get().iter().map(|v| v.0).collect()
}

fn channel_volumes(values: &[u32]) -> ChannelVolumes {
    let mut volume = ChannelVolumes::default();
    volume.set_len(values.len().clamp(1, 32) as u8);
    for (slot, value) in volume.get_mut().iter_mut().zip(values) {
        *slot = Volume(*value);
    }
    volume
}

fn availability(available: pa::def::PortAvailable) -> Availability {
    match available {
        pa::def::PortAvailable::No => Availability::No,
        pa::def::PortAvailable::Yes => Availability::Yes,
        _ => Availability::Unknown,
    }
}

macro_rules! port {
    ($p:expr) => {
        Port { name: text(&$p.name), description: text(&$p.description), available: availability($p.available) }
    };
}

fn sink(info: &pa::context::introspect::SinkInfo<'_>) -> RawDevice {
    RawDevice {
        index: info.index,
        name: text(&info.name),
        description: text(&info.description),
        props: props(&info.proplist),
        ports: info.ports.iter().map(|p| port!(p)).collect(),
        active_port: info.active_port.as_ref().map(|p| text(&p.name)),
        volume: volume(&info.volume),
        muted: info.mute,
        card: info.card,
        monitor_of: None,
    }
}

fn source(info: &pa::context::introspect::SourceInfo<'_>) -> RawDevice {
    RawDevice {
        index: info.index,
        name: text(&info.name),
        description: text(&info.description),
        props: props(&info.proplist),
        ports: info.ports.iter().map(|p| port!(p)).collect(),
        active_port: info.active_port.as_ref().map(|p| text(&p.name)),
        volume: volume(&info.volume),
        muted: info.mute,
        card: info.card,
        monitor_of: info.monitor_of_sink,
    }
}

fn stream(info: &pa::context::introspect::SinkInputInfo<'_>) -> RawStream {
    RawStream {
        index: info.index,
        name: text(&info.name),
        sink: info.sink,
        volume: volume(&info.volume),
        muted: info.mute,
        corked: info.corked,
        props: props(&info.proplist),
    }
}

fn card(info: &pa::context::introspect::CardInfo<'_>) -> RawCard {
    RawCard {
        index: info.index,
        name: text(&info.name),
        props: props(&info.proplist),
        profiles: info
            .profiles
            .iter()
            .map(|p| Profile {
                name: text(&p.name),
                description: Some(text(&p.description)).filter(|d| !d.is_empty()).unwrap_or_else(|| text(&p.name)),
                available: p.available,
                priority: p.priority,
            })
            .collect(),
        active_profile: info.active_profile.as_ref().map(|p| text(&p.name)),
        ports: info
            .ports
            .iter()
            .map(|p| CardPort {
                name: text(&p.name),
                description: text(&p.description),
                available: availability(p.available),
                output: p.direction.contains(pa::direction::FlagSet::OUTPUT),
                profiles: p.profiles.iter().map(|profile| text(&profile.name)).collect(),
                product: p.proplist.get_str("device.product.name").unwrap_or_default(),
                icon: p.proplist.get_str("device.icon_name").unwrap_or_default(),
            })
            .collect(),
    }
}

/// A list's callback: the items copied, sent whole at its end
macro_rules! listing {
    ($connection:expr, $info:ident, |$introspect:ident, $callback:ident| $start:expr, $convert:expr) => {{
        let (sender, answer) = oneshot::channel();
        let mut sender = Some(sender);
        let mut items = Vec::new();
        let $callback = move |result: ListResult<&pa::context::introspect::$info<'_>>| match result {
            ListResult::Item(info) => items.push($convert(info)),
            ListResult::End => {
                if let Some(sender) = sender.take() {
                    let _ = sender.send(Ok(std::mem::take(&mut items)));
                }
            }
            ListResult::Error => {
                if let Some(sender) = sender.take() {
                    let _ = sender.send(Err(PulseError::Server("no such object".into())));
                }
            }
        };
        $connection.with(|context| {
            let $introspect = context.introspect();
            $start;
        })?;
        $connection.wait(answer).await?
    }};
}

/// An operation's callback that tells whether it worked
fn done() -> (impl FnMut(bool) + 'static, oneshot::Receiver<bool>) {
    let (sender, answer) = oneshot::channel();
    let mut sender = Some(sender);
    (
        move |ok: bool| {
            if let Some(sender) = sender.take() {
                let _ = sender.send(ok);
            }
        },
        answer,
    )
}

struct Inner {
    mainloop: RefCell<Mainloop>,
    context: RefCell<Context>,
    /// True once the connection is lost: every answer still awaited is Closed (libpulse calls no
    /// callback of an operation the lost connection took with it)
    gone: watch::Receiver<bool>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let mainloop = self.mainloop.get_mut();
        mainloop.lock();
        self.context.get_mut().disconnect();
        mainloop.unlock();
        mainloop.stop();
    }
}

/// A connection; clones share it (in this thread). Gone when the server goes: the events' channel
/// says Gone, and requests answer Closed.
#[derive(Clone)]
pub struct Connection {
    inner: Rc<Inner>,
}

impl Connection {
    /// Connects to the server ($PULSE_SERVER, else the session's: libpulse's own rules), as `name`,
    /// and subscribes to every change of devices, streams, cards and the server. In a LocalSet.
    pub async fn connect(name: &str) -> Result<(Connection, mpsc::UnboundedReceiver<Event>), PulseError> {
        let mut mainloop = Mainloop::new().ok_or(PulseError::Closed)?;
        let mut proplist = Proplist::new().ok_or(PulseError::Closed)?;
        let _ = proplist.set_str(pa::proplist::properties::APPLICATION_NAME, name);
        let _ = proplist.set_str(pa::proplist::properties::APPLICATION_ID, "org.maia.audio");
        let mut context = Context::new_with_proplist(&mainloop, name, &proplist).ok_or(PulseError::Closed)?;

        // The state's changes wake this thread; it reads the state itself
        let (states, mut state_changed) = mpsc::unbounded_channel::<()>();
        context.set_state_callback(Some(Box::new(move || {
            let _ = states.send(());
        })));
        mainloop.start().map_err(|_| PulseError::Closed)?;
        mainloop.lock();
        let connected = context.connect(None, FlagSet::NOAUTOSPAWN, None);
        mainloop.unlock();
        let (lost, gone) = watch::channel(false);
        let inner = Rc::new(Inner { mainloop: RefCell::new(mainloop), context: RefCell::new(context), gone });
        let connection = Connection { inner };
        connected.map_err(|_| PulseError::Closed)?;

        loop {
            match connection.state() {
                State::Ready => break,
                State::Failed | State::Terminated => return Err(PulseError::Closed),
                _ => {}
            }
            if state_changed.recv().await.is_none() {
                return Err(PulseError::Closed);
            }
        }

        // The connection lost: every answer awaited is Closed, and the events say Gone
        let (events, received) = mpsc::unbounded_channel();
        let watcher = connection.clone();
        let gone_event = events.clone();
        tokio::task::spawn_local(async move {
            while state_changed.recv().await.is_some() {
                if matches!(watcher.state(), State::Failed | State::Terminated) {
                    break;
                }
            }
            let _ = lost.send(true);
            let _ = gone_event.send(Event::Gone);
        });

        let changes = events.clone();
        connection.with(|context| {
            context.set_subscribe_callback(Some(Box::new(move |facility: Option<PaFacility>, operation: Option<PaOperation>, index: u32| {
                let facility = match facility {
                    Some(PaFacility::Sink) => Facility::Sink,
                    Some(PaFacility::Source) => Facility::Source,
                    Some(PaFacility::SinkInput) => Facility::Stream,
                    Some(PaFacility::Card) => Facility::Card,
                    Some(PaFacility::Server) => Facility::Server,
                    _ => return,
                };
                let removed = operation == Some(PaOperation::Removed);
                let _ = changes.send(Event::Changed { facility, index, removed });
            })));
        })?;
        let (callback, answer) = done();
        connection.with(|context| {
            let mask = InterestMaskSet::SINK | InterestMaskSet::SOURCE | InterestMaskSet::SINK_INPUT | InterestMaskSet::CARD | InterestMaskSet::SERVER;
            context.subscribe(mask, callback);
        })?;
        connection.outcome(answer, "subscribing").await?;
        drop(events);
        Ok((connection, received))
    }

    /// An answer, or Closed when the connection is lost first
    async fn wait<T>(&self, answer: oneshot::Receiver<T>) -> Result<T, PulseError> {
        let mut gone = self.inner.gone.clone();
        tokio::select! {
            answer = answer => answer.map_err(|_| PulseError::Closed),
            _ = gone.wait_for(|lost| *lost) => Err(PulseError::Closed),
        }
    }

    async fn outcome(&self, answer: oneshot::Receiver<bool>, what: &str) -> Result<(), PulseError> {
        match self.wait(answer).await? {
            true => Ok(()),
            false => Err(PulseError::Server(format!("{what} refused"))),
        }
    }

    fn state(&self) -> State {
        let mut mainloop = self.inner.mainloop.borrow_mut();
        mainloop.lock();
        let state = self.inner.context.borrow().get_state();
        mainloop.unlock();
        state
    }

    /// Starts an operation under the loop's lock (never awaits while holding it)
    fn with<T>(&self, start: impl FnOnce(&mut Context) -> T) -> Result<T, PulseError> {
        let mut mainloop = self.inner.mainloop.borrow_mut();
        mainloop.lock();
        let mut context = self.inner.context.borrow_mut();
        let ready = context.get_state() == State::Ready;
        let result = ready.then(|| start(&mut context));
        drop(context);
        mainloop.unlock();
        result.ok_or(PulseError::Closed)
    }

    pub async fn server(&self) -> Result<RawServer, PulseError> {
        let (sender, answer) = oneshot::channel();
        let mut sender = Some(sender);
        self.with(|context| {
            context.introspect().get_server_info(move |info| {
                if let Some(sender) = sender.take() {
                    let _ = sender.send(RawServer {
                        name: text(&info.server_name),
                        version: text(&info.server_version),
                        default_sink: text(&info.default_sink_name),
                        default_source: text(&info.default_source_name),
                    });
                }
            });
        })?;
        self.wait(answer).await
    }

    pub async fn sinks(&self) -> Result<Vec<RawDevice>, PulseError> {
        listing!(self, SinkInfo, |i, callback| i.get_sink_info_list(callback), sink)
    }
    pub async fn sources(&self) -> Result<Vec<RawDevice>, PulseError> {
        listing!(self, SourceInfo, |i, callback| i.get_source_info_list(callback), source)
    }
    pub async fn streams(&self) -> Result<Vec<RawStream>, PulseError> {
        listing!(self, SinkInputInfo, |i, callback| i.get_sink_input_info_list(callback), stream)
    }
    pub async fn cards(&self) -> Result<Vec<RawCard>, PulseError> {
        listing!(self, CardInfo, |i, callback| i.get_card_info_list(callback), card)
    }

    /// One object by its index; None: gone
    pub async fn sink(&self, index: u32) -> Result<Option<RawDevice>, PulseError> {
        let found = listing!(self, SinkInfo, |i, callback| i.get_sink_info_by_index(index, callback), sink);
        Ok(gone(found)?.and_then(first))
    }
    pub async fn source(&self, index: u32) -> Result<Option<RawDevice>, PulseError> {
        let found = listing!(self, SourceInfo, |i, callback| i.get_source_info_by_index(index, callback), source);
        Ok(gone(found)?.and_then(first))
    }
    pub async fn stream(&self, index: u32) -> Result<Option<RawStream>, PulseError> {
        let found = listing!(self, SinkInputInfo, |i, callback| i.get_sink_input_info(index, callback), stream);
        Ok(gone(found)?.and_then(first))
    }
    pub async fn card(&self, index: u32) -> Result<Option<RawCard>, PulseError> {
        let found = listing!(self, CardInfo, |i, callback| i.get_card_info_by_index(index, callback), card);
        Ok(gone(found)?.and_then(first))
    }

    pub async fn set_default_sink(&self, name: &str) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.set_default_sink(name, callback);
        })?;
        self.outcome(answer, "the default output").await
    }

    pub async fn set_default_source(&self, name: &str) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.set_default_source(name, callback);
        })?;
        self.outcome(answer, "the default input").await
    }

    pub async fn set_sink_volume(&self, index: u32, values: &[u32]) -> Result<(), PulseError> {
        let (callback, answer) = done();
        let volume = channel_volumes(values);
        self.with(|context| {
            context.introspect().set_sink_volume_by_index(index, &volume, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "a volume").await
    }

    pub async fn set_source_volume(&self, index: u32, values: &[u32]) -> Result<(), PulseError> {
        let (callback, answer) = done();
        let volume = channel_volumes(values);
        self.with(|context| {
            context.introspect().set_source_volume_by_index(index, &volume, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "a volume").await
    }

    pub async fn set_sink_port(&self, index: u32, port: &str) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.introspect().set_sink_port_by_index(index, port, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "a port").await
    }

    pub async fn set_source_port(&self, index: u32, port: &str) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.introspect().set_source_port_by_index(index, port, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "a port").await
    }

    pub async fn set_sink_mute(&self, index: u32, mute: bool) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.introspect().set_sink_mute_by_index(index, mute, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "muting").await
    }

    pub async fn set_source_mute(&self, index: u32, mute: bool) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.introspect().set_source_mute_by_index(index, mute, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "muting").await
    }

    pub async fn set_stream_volume(&self, index: u32, values: &[u32]) -> Result<(), PulseError> {
        let (callback, answer) = done();
        let volume = channel_volumes(values);
        self.with(|context| {
            context.introspect().set_sink_input_volume(index, &volume, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "an application's volume").await
    }

    pub async fn set_stream_mute(&self, index: u32, mute: bool) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.introspect().set_sink_input_mute(index, mute, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "muting an application").await
    }

    pub async fn move_stream(&self, index: u32, sink: u32) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.introspect().move_sink_input_by_index(index, sink, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "moving an application").await
    }

    pub async fn set_card_profile(&self, index: u32, profile: &str) -> Result<(), PulseError> {
        let (callback, answer) = done();
        self.with(|context| {
            context.introspect().set_card_profile_by_index(index, profile, Some(Box::new(callback)));
        })?;
        self.outcome(answer, "a profile").await
    }
}

/// A server error on a lookup is the object gone
fn gone<T>(result: Result<T, PulseError>) -> Result<Option<T>, PulseError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(PulseError::Server(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn first<T>(items: Vec<T>) -> Option<T> {
    items.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_go_through_libpulses_type() {
        assert_eq!(volume(&channel_volumes(&[0x8000, 0x10000])), vec![0x8000, 0x10000]);
        // Never an empty volume (libpulse needs a channel)
        assert_eq!(volume(&channel_volumes(&[])).len(), 1);
    }

    #[test]
    fn lookups_that_fail_are_gone() {
        assert_eq!(gone::<u32>(Err(PulseError::Server("x".into()))), Ok(None));
        assert_eq!(gone::<u32>(Err(PulseError::Closed)), Err(PulseError::Closed));
        assert_eq!(gone(Ok(3)), Ok(Some(3)));
    }
}
