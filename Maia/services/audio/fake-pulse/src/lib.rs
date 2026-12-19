#![forbid(unsafe_code)]

//! A PulseAudio server for the audio service's tests and interface work (not part of the service):
//! a server of its own on a Unix socket, speaking the real protocol to libpulse (the service's
//! connection is the one it uses with pipewire-pulse), with no sound at all. The protocol's
//! encoding is the pulseaudio crate's (pure Rust); the program maia-fake-pulse-server runs it for
//! tests in other languages (Maia.Audio, Maia Settings). It plays a laptop like the user's: built-in
//! speakers, a monitor's sound over HDMI (plugged in or not), a microphone, a card with a speakers
//! and a headphones profile, and Firefox playing.
//!
//! Volumes, mutes, the defaults, moves and profiles are taken as asked and told to the subscribed
//! clients as the server would. A test changes the world through `FakeServer` (a monitor plugged
//! in, an application starting).

use std::cell::RefCell;
use std::ffi::CString;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;

use pulseaudio::protocol::{
    self, ChannelMap, ChannelVolume, Command, Prop, Props, SubscriptionEvent, SubscriptionEventFacility as Facility,
    SubscriptionEventType as EventType, Volume,
};
use pulseaudio::protocol::port_info::{PortAvailable, PortDirection, PortType};
use tokio::io::AsyncWriteExt;
use tokio::net::UnixListener;
use tokio::sync::mpsc;

/// The server's 100 %
const NORMAL: u32 = 0x10000;

/// A whole message: its descriptor and its payload
type Frame = Vec<u8>;

/// One whole message from the socket
async fn read_frame(reader: &mut (impl tokio::io::AsyncRead + Unpin)) -> std::io::Result<Frame> {
    use tokio::io::AsyncReadExt;
    let mut frame = vec![0u8; protocol::DESCRIPTOR_SIZE];
    reader.read_exact(&mut frame).await?;
    let length = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
    if length > 16 * 1024 * 1024 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "a message too long"));
    }
    frame.resize(protocol::DESCRIPTOR_SIZE + length, 0);
    reader.read_exact(&mut frame[protocol::DESCRIPTOR_SIZE..]).await?;
    Ok(frame)
}

/// The protocol version the fake server speaks: 33, the last one before ports got an availability
/// group and a type, which the crate writes for a sink but not for a source (its reader expects
/// them; pipewire-pulse writes them, so the service reads the real server at the latest version)
const VERSION: u16 = 33;

pub const SPEAKER: &str = "alsa_output.pci-0000_00_1f.3.HiFi__Speaker__sink";
pub const HEADPHONES: &str = "alsa_output.pci-0000_00_1f.3.HiFi__Headphones__sink";
pub const SPEAKER_PORT: &str = "[Out] Speaker";
pub const HEADPHONES_PORT: &str = "[Out] Headphones";
pub const HDMI: &str = "alsa_output.pci-0000_00_1f.3.HiFi__HDMI1__sink";
pub const MIC: &str = "alsa_input.pci-0000_00_1f.3.HiFi__Mic1__source";
pub const CARD: &str = "alsa_card.pci-0000_00_1f.3";
pub const SPEAKER_PROFILE: &str = "HiFi (HDMI1, Mic1, Speaker)";
pub const HEADPHONES_PROFILE: &str = "HiFi (HDMI1, Headphones, Mic1)";

fn c(text: &str) -> CString {
    CString::new(text).unwrap_or_default()
}

/// What libpulse checks in every device and stream: a valid sample spec, a channel map and a
/// volume of as many channels, and (for an output) at least one format
fn spec() -> protocol::SampleSpec {
    protocol::SampleSpec { format: protocol::SampleFormat::S16Le, channels: 2, sample_rate: 48000 }
}

fn pcm() -> protocol::FormatInfo {
    protocol::FormatInfo::new(protocol::FormatEncoding::Pcm)
}

fn props(pairs: &[(Prop, &str)]) -> Props {
    let mut props = Props::new();
    for (key, value) in pairs {
        props.set(*key, c(value));
    }
    props
}

fn stereo(level: f32) -> ChannelVolume {
    let mut volume = ChannelVolume::empty();
    for _ in 0..2 {
        volume.push(Volume::from_u32_clamped((level * NORMAL as f32).round() as u32));
    }
    volume
}

fn port(name: &str, description: &str, available: PortAvailable, port_type: PortType) -> protocol::port_info::PortInfo {
    protocol::port_info::PortInfo {
        name: c(name),
        description: Some(c(description)),
        dir: PortDirection::Output,
        priority: 100,
        available,
        port_type,
        availability_group: None,
    }
}

fn sink(index: u32, name: &str, description: &str, port: protocol::port_info::PortInfo, icon: &str, level: f32) -> protocol::SinkInfo {
    protocol::SinkInfo {
        index,
        name: c(name),
        description: Some(c(&format!("Raptor Lake-P/U/H cAVS {description}"))),
        props: props(&[(Prop::DeviceBus, "pci"), (Prop::DeviceIconName, icon), (Prop::DeviceProductName, "Raptor Lake-P/U/H cAVS")]),
        sample_spec: spec(),
        channel_map: ChannelMap::stereo(),
        cvolume: stereo(level),
        base_volume: Volume::from_u32_clamped(NORMAL),
        card_index: Some(1),
        ports: vec![port],
        active_port: 0,
        formats: vec![pcm()],
        ..Default::default()
    }
}

fn source(index: u32, name: &str, monitor_of: Option<u32>) -> protocol::SourceInfo {
    let mut port = port("[In] Mic1", "Stereo Microphone", PortAvailable::Unknown, PortType::Mic);
    port.dir = PortDirection::Input;
    protocol::SourceInfo {
        index,
        name: c(name),
        description: Some(c("Raptor Lake-P/U/H cAVS Stereo Microphone")),
        props: props(&[(Prop::DeviceBus, "pci"), (Prop::DeviceProductName, "Raptor Lake-P/U/H cAVS")]),
        sample_spec: spec(),
        channel_map: ChannelMap::stereo(),
        cvolume: stereo(1.0),
        base_volume: Volume::from_u32_clamped(NORMAL),
        formats: vec![pcm()],
        monitor_of_sink_index: monitor_of,
        monitor_of_sink_name: monitor_of.map(|_| c(SPEAKER)),
        card_index: Some(1),
        ports: vec![port],
        active_port: 0,
        ..Default::default()
    }
}

fn profile(name: &str, priority: u32, available: bool) -> protocol::CardProfileInfo {
    protocol::CardProfileInfo { name: c(name), description: Some(c(name)), priority, available: u32::from(available), num_sinks: 2, num_sources: 1 }
}

/// A port of the card, in the profiles named
fn card_port(name: &str, description: &str, output: bool, available: PortAvailable, port_type: PortType, profiles: &[&str], product: &str) -> protocol::CardPortInfo {
    protocol::CardPortInfo {
        name: c(name),
        port_type,
        description: Some(c(description)),
        props: if product.is_empty() { Props::new() } else { props(&[(Prop::DeviceProductName, product)]) },
        // The crate's names are the other way round: its Input is PA_DIRECTION_OUTPUT (1), a
        // sink's side, as its own comment says
        dir: if output { PortDirection::Input } else { PortDirection::Output },
        priority: 100,
        available,
        availability_group: None,
        profiles: profiles.iter().map(|p| c(p)).collect(),
        latency_offset: 0,
    }
}

fn speaker() -> protocol::SinkInfo {
    sink(10, SPEAKER, "Speaker", port(SPEAKER_PORT, "Speaker", PortAvailable::Unknown, PortType::Speaker), "audio-speakers", 0.7)
}

fn headphones() -> protocol::SinkInfo {
    sink(12, HEADPHONES, "Headphones", port(HEADPHONES_PORT, "Headphones", PortAvailable::Yes, PortType::Headphones), "audio-headphones", 0.5)
}

/// An application that plays
pub fn playing(index: u32, app: &str, binary: &str, title: &str, sink: u32) -> protocol::SinkInputInfo {
    protocol::SinkInputInfo {
        index,
        name: c(title),
        props: props(&[(Prop::ApplicationName, app), (Prop::ApplicationProcessBinary, binary), (Prop::MediaName, title)]),
        sink_index: sink,
        sample_spec: spec(),
        channel_map: ChannelMap::stereo(),
        format: pcm(),
        cvolume: stereo(1.0),
        has_volume: true,
        volume_writable: true,
        ..Default::default()
    }
}

/// What the fake server has
pub struct World {
    pub default_sink: String,
    pub default_source: String,
    pub sinks: Vec<protocol::SinkInfo>,
    pub sources: Vec<protocol::SourceInfo>,
    pub streams: Vec<protocol::SinkInputInfo>,
    pub cards: Vec<protocol::CardInfo>,
    subscribed: Vec<mpsc::UnboundedSender<Frame>>,
}

impl World {
    /// The laptop: speakers at 70 % (default), the monitor's HDMI sound (plugged in), a
    /// microphone, Firefox playing on the speakers
    pub fn laptop() -> World {
        World {
            default_sink: SPEAKER.into(),
            default_source: MIC.into(),
            sinks: vec![
                speaker(),
                sink(11, HDMI, "HDMI / DisplayPort 1 Output", port("[Out] HDMI1", "HDMI / DisplayPort 1 Output", PortAvailable::Yes, PortType::Hdmi), "video-display", 1.0),
            ],
            sources: vec![source(20, MIC, None), source(21, &format!("{SPEAKER}.monitor"), Some(10))],
            streams: vec![playing(30, "Firefox", "firefox", "Lofi radio", 10)],
            cards: vec![protocol::CardInfo {
                index: 1,
                name: c(CARD),
                props: props(&[(Prop::DeviceDescription, "Raptor Lake-P/U/H cAVS")]),
                owner_module_index: None,
                driver: None,
                // As the user's Intel SOF card (UCM): the speakers and the headphones in two profiles,
                // the monitor's HDMI and the microphone in both
                ports: vec![
                    card_port(SPEAKER_PORT, "Speaker", true, PortAvailable::Unknown, PortType::Speaker, &[SPEAKER_PROFILE], ""),
                    card_port(HEADPHONES_PORT, "Headphones", true, PortAvailable::No, PortType::Headphones, &[HEADPHONES_PROFILE], ""),
                    card_port("[Out] HDMI1", "HDMI / DisplayPort 1 Output", true, PortAvailable::Yes, PortType::Hdmi, &[SPEAKER_PROFILE, HEADPHONES_PROFILE], "DELL U2725QE"),
                    card_port("[In] Mic1", "Stereo Microphone", false, PortAvailable::Unknown, PortType::Mic, &[SPEAKER_PROFILE, HEADPHONES_PROFILE], ""),
                ],
                profiles: vec![
                    profile(SPEAKER_PROFILE, 100, true),
                    profile(HEADPHONES_PROFILE, 200, false),
                    profile("pro-audio", 1, true),
                    profile("off", 0, true),
                ],
                active_profile: Some(c(SPEAKER_PROFILE)),
            }],
            subscribed: Vec::new(),
        }
    }

    /// Tells every subscribed client of a change
    pub fn event(&mut self, facility: Facility, event_type: EventType, index: u32) {
        let mut frame = Vec::new();
        let event = SubscriptionEvent { event_facility: facility, event_type, index: Some(index) };
        if protocol::write_command_message(&mut frame, u32::MAX, &Command::SubscribeEvent(event), VERSION).is_ok() {
            self.subscribed.retain(|client| client.send(frame.clone()).is_ok());
        }
    }

    fn sink_mut(&mut self, index: Option<u32>, name: Option<&CString>) -> Option<&mut protocol::SinkInfo> {
        self.sinks.iter_mut().find(|s| index == Some(s.index) || name == Some(&s.name))
    }

    fn source_mut(&mut self, index: Option<u32>, name: Option<&CString>) -> Option<&mut protocol::SourceInfo> {
        self.sources.iter_mut().find(|s| index == Some(s.index) || name == Some(&s.name))
    }

    /// The monitor's cable in or out
    pub fn plug_monitor(&mut self, plugged: bool) {
        if let Some(sink) = self.sinks.iter_mut().find(|s| s.name.to_bytes() == HDMI.as_bytes()) {
            sink.ports[0].available = if plugged { PortAvailable::Yes } else { PortAvailable::No };
            let index = sink.index;
            self.event(Facility::Sink, EventType::Changed, index);
        }
    }

    /// The headphones' jack: the port and its profile available or not (switching profiles is
    /// WirePlumber's, not the server's: this does not)
    pub fn plug_headphones(&mut self, plugged: bool) {
        let Some(card) = self.cards.first_mut() else { return };
        if let Some(port) = card.ports.iter_mut().find(|p| p.name.to_bytes() == HEADPHONES_PORT.as_bytes()) {
            port.available = if plugged { PortAvailable::Yes } else { PortAvailable::No };
        }
        if let Some(profile) = card.profiles.iter_mut().find(|p| p.name.to_bytes() == HEADPHONES_PROFILE.as_bytes()) {
            profile.available = u32::from(plugged);
        }
        let index = card.index;
        self.event(Facility::Card, EventType::Changed, index);
        // The headphones' device, if its profile is on, tells it too
        if let Some(sink) = self.sinks.iter_mut().find(|s| s.name.to_bytes() == HEADPHONES.as_bytes()) {
            sink.ports[0].available = if plugged { PortAvailable::Yes } else { PortAvailable::No };
            let index = sink.index;
            self.event(Facility::Sink, EventType::Changed, index);
        }
    }

    pub fn active_profile(&self) -> String {
        self.cards.first().and_then(|c| c.active_profile.as_ref()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    }

    pub fn add_stream(&mut self, stream: protocol::SinkInputInfo) {
        let index = stream.index;
        self.streams.push(stream);
        self.event(Facility::SinkInput, EventType::New, index);
    }

    pub fn remove_stream(&mut self, index: u32) {
        self.streams.retain(|s| s.index != index);
        self.event(Facility::SinkInput, EventType::Removed, index);
    }

    /// A request's reply (None: an acknowledgement); Err: the server's error
    fn handle(&mut self, command: Command, reply: &mut dyn FnMut(&dyn ReplyWriter)) -> Result<bool, protocol::PulseError> {
        use protocol::PulseError::{Invalid, NoEntity};
        let server = |w: &World| protocol::ServerInfo {
            server_name: Some(c("PulseAudio (on PipeWire, fake)")),
            server_version: Some(c("15.0.0")),
            default_sink_name: Some(c(&w.default_sink)),
            default_source_name: Some(c(&w.default_source)),
            sample_spec: spec(),
            channel_map: ChannelMap::stereo(),
            ..Default::default()
        };
        match command {
            Command::GetServerInfo => reply(&server(self)),
            Command::GetSinkInfoList => reply(&self.sinks.clone()),
            Command::GetSourceInfoList => reply(&self.sources.clone()),
            Command::GetSinkInputInfoList => reply(&self.streams.clone()),
            Command::GetCardInfoList => reply(&self.cards.clone()),
            Command::GetSinkInfo(get) => reply(&self.sink_mut(get.index, get.name.as_ref()).ok_or(NoEntity)?.clone()),
            Command::GetSourceInfo(get) => reply(&self.source_mut(get.index, get.name.as_ref()).ok_or(NoEntity)?.clone()),
            Command::GetSinkInputInfo(index) => reply(&self.streams.iter().find(|s| s.index == index).ok_or(NoEntity)?.clone()),
            Command::GetCardInfo(get) => reply(&self.cards.iter().find(|c| get.index == Some(c.index)).ok_or(NoEntity)?.clone()),
            Command::SetSinkVolume(p) => {
                let sink = self.sink_mut(p.device_index, p.device_name.as_ref()).ok_or(NoEntity)?;
                sink.cvolume = p.volume;
                let index = sink.index;
                self.event(Facility::Sink, EventType::Changed, index);
                return Ok(false);
            }
            Command::SetSourceVolume(p) => {
                let source = self.source_mut(p.device_index, p.device_name.as_ref()).ok_or(NoEntity)?;
                source.cvolume = p.volume;
                let index = source.index;
                self.event(Facility::Source, EventType::Changed, index);
                return Ok(false);
            }
            Command::SetSinkMute(p) => {
                let sink = self.sink_mut(p.device_index, p.device_name.as_ref()).ok_or(NoEntity)?;
                sink.muted = p.mute;
                let index = sink.index;
                self.event(Facility::Sink, EventType::Changed, index);
                return Ok(false);
            }
            Command::SetSourceMute(p) => {
                let source = self.source_mut(p.device_index, p.device_name.as_ref()).ok_or(NoEntity)?;
                source.muted = p.mute;
                let index = source.index;
                self.event(Facility::Source, EventType::Changed, index);
                return Ok(false);
            }
            Command::SetDefaultSink(name) => {
                self.sink_mut(None, Some(&name)).ok_or(NoEntity)?;
                self.default_sink = name.to_string_lossy().into_owned();
                self.event(Facility::Server, EventType::Changed, 0);
                return Ok(false);
            }
            Command::SetDefaultSource(name) => {
                self.source_mut(None, Some(&name)).ok_or(NoEntity)?;
                self.default_source = name.to_string_lossy().into_owned();
                self.event(Facility::Server, EventType::Changed, 0);
                return Ok(false);
            }
            Command::SetSinkInputVolume(p) => {
                let stream = self.streams.iter_mut().find(|s| s.index == p.index).ok_or(NoEntity)?;
                stream.cvolume = p.volume;
                self.event(Facility::SinkInput, EventType::Changed, p.index);
                return Ok(false);
            }
            Command::SetSinkInputMute(p) => {
                let stream = self.streams.iter_mut().find(|s| s.index == p.index).ok_or(NoEntity)?;
                stream.muted = p.mute;
                self.event(Facility::SinkInput, EventType::Changed, p.index);
                return Ok(false);
            }
            Command::MoveSinkInput(p) => {
                let sink = self.sink_mut(p.device_index, p.device_name.as_ref()).ok_or(NoEntity)?.index;
                let index = p.index.ok_or(Invalid)?;
                let stream = self.streams.iter_mut().find(|s| s.index == index).ok_or(NoEntity)?;
                stream.sink_index = sink;
                self.event(Facility::SinkInput, EventType::Changed, index);
                return Ok(false);
            }
            Command::SetCardProfile(p) => {
                let card = self.cards.iter_mut().find(|c| p.card_index == Some(c.index)).ok_or(NoEntity)?;
                if !card.profiles.iter().any(|profile| profile.name == p.profile_name) {
                    return Err(Invalid);
                }
                let to_headphones = p.profile_name.to_bytes() == HEADPHONES_PROFILE.as_bytes();
                card.active_profile = Some(p.profile_name);
                let index = card.index;
                self.event(Facility::Card, EventType::Changed, index);
                // The analog output of the new profile instead of the old one (as with UCM), the
                // default on it when the old one was (as WirePlumber chooses)
                let (gone, came) = if to_headphones { (speaker(), headphones()) } else { (headphones(), speaker()) };
                if self.sinks.iter().any(|s| s.index == gone.index) {
                    self.sinks.retain(|s| s.index != gone.index);
                    self.event(Facility::Sink, EventType::Removed, gone.index);
                    if self.default_sink.as_bytes() == gone.name.to_bytes() {
                        self.default_sink = came.name.to_string_lossy().into_owned();
                        self.event(Facility::Server, EventType::Changed, 0);
                    }
                }
                if !self.sinks.iter().any(|s| s.index == came.index) {
                    let index = came.index;
                    self.sinks.push(came);
                    self.event(Facility::Sink, EventType::New, index);
                }
                return Ok(false);
            }
            Command::SetSinkPort(p) | Command::SetSourcePort(p) => {
                let has = self.sinks.iter().map(|s| (s.index, &s.ports)).chain(self.sources.iter().map(|s| (s.index, &s.ports)))
                    .any(|(index, ports)| p.index == Some(index) && ports.iter().any(|port| port.name == p.port_name));
                return if has { Ok(false) } else { Err(NoEntity) };
            }
            _ => return Err(protocol::PulseError::NotImplemented),
        }
        Ok(true)
    }
}

/// A reply of any type, written as the server writes it
trait ReplyWriter {
    fn write(&self, seq: u32, version: u16) -> Result<Frame, protocol::ProtocolError>;
}

impl<T: protocol::CommandReply> ReplyWriter for T {
    fn write(&self, seq: u32, version: u16) -> Result<Frame, protocol::ProtocolError> {
        let mut frame = Vec::new();
        protocol::write_reply_message(&mut frame, seq, self, version)?;
        Ok(frame)
    }
}

/// A fake server running in this thread's LocalSet; its world is the test's to change
#[derive(Clone)]
pub struct FakeServer {
    pub world: Rc<RefCell<World>>,
}

impl FakeServer {
    /// Listens on `path` (in a LocalSet)
    pub fn start(path: &Path, world: World) -> std::io::Result<FakeServer> {
        let _ = std::fs::remove_file(path);
        let listener = UnixListener::bind(path)?;
        let server = FakeServer { world: Rc::new(RefCell::new(world)) };
        let world = server.world.clone();
        tokio::task::spawn_local(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::task::spawn_local(client(stream, world.clone()));
            }
        });
        Ok(server)
    }
}

async fn client(stream: tokio::net::UnixStream, world: Rc<RefCell<World>>) {
    let (mut reader, mut writer) = stream.into_split();
    let (out, mut outgoing) = mpsc::unbounded_channel::<Frame>();
    tokio::task::spawn_local(async move {
        while let Some(frame) = outgoing.recv().await {
            if writer.write_all(&frame).await.is_err() {
                break;
            }
        }
    });
    let mut version = VERSION;
    while let Ok(frame) = read_frame(&mut reader).await {
        let Ok((seq, command)) = protocol::read_command_message(&mut Cursor::new(&frame), version) else {
            continue;
        };
        let mut answer = Vec::new();
        match command {
            Command::Auth(params) => {
                version = params.version.min(VERSION);
                let reply = protocol::AuthReply { version, ..Default::default() };
                let _ = protocol::write_reply_message(&mut answer, seq, &reply, version);
            }
            Command::SetClientName(_) => {
                let _ = protocol::write_reply_message(&mut answer, seq, &protocol::SetClientNameReply { client_id: 1 }, version);
            }
            Command::Subscribe(_) => {
                world.borrow_mut().subscribed.push(out.clone());
                let _ = protocol::write_ack_message(&mut answer, seq);
            }
            command => {
                let mut written = None;
                let outcome = world.borrow_mut().handle(command, &mut |reply| written = Some(ReplyWriter::write(reply, seq, version)));
                match (outcome, written) {
                    (Ok(true), Some(Ok(frame))) => answer = frame,
                    (Ok(_), _) => {
                        let _ = protocol::write_ack_message(&mut answer, seq);
                    }
                    (Err(error), _) => {
                        let _ = protocol::write_error(&mut answer, seq, &error);
                    }
                }
            }
        }
        if out.send(answer).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<T: protocol::CommandReply + std::fmt::Debug>(what: &str, value: &T) {
        let frame = ReplyWriter::write(value, 5, VERSION).unwrap();
        let read = protocol::read_reply_message::<T>(&mut Cursor::new(&frame), VERSION);
        assert!(read.is_ok(), "{what}: {:?}", read.err());
    }

    #[test]
    fn replies_read_back() {
        let world = World::laptop();
        roundtrip("server", &protocol::ServerInfo { channel_map: ChannelMap::stereo(), ..Default::default() });
        roundtrip("sink", &world.sinks[0]);
        roundtrip("sinks", &world.sinks);
        roundtrip("source", &world.sources[0]);
        roundtrip("sources", &world.sources);
        roundtrip("streams", &world.streams);
        roundtrip("cards", &world.cards);
    }
}
