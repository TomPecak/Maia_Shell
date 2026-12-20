//! What the service knows of the sound server: its devices, streams and cards as the server reports
//! them (owned copies, by the server's index), the default devices, and Maia's own setting
//! (over-amplification). Clients get it as model.rs makes it.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{self, Card, CardPort, Device, RawCard, RawDevice, RawServer, RawStream, Stream};

/// One step of the volume keys
pub const STEP: f32 = 0.05;
/// The loudest volume with over-amplification
pub const LOUDEST: f32 = 1.5;

#[derive(Default)]
pub struct Audio {
    pub available: bool,
    pub server: String,
    default_sink: String,
    default_source: String,
    sinks: BTreeMap<u32, RawDevice>,
    sources: BTreeMap<u32, RawDevice>,
    streams: BTreeMap<u32, RawStream>,
    cards: BTreeMap<u32, RawCard>,
    pub over_amplification: bool,
}

/// What changed on a card: the jacks plugged in and pulled out (port ids, the outputs first), and
/// the changes in words for the log
#[derive(Debug, Default, PartialEq)]
pub struct CardEvents {
    pub plugged: Vec<String>,
    pub unplugged: Vec<String>,
    pub changes: Vec<String>,
}

/// What a client asks about: a device of either kind
pub enum Target<'a> {
    Output(&'a RawDevice),
    Input(&'a RawDevice),
}

impl Audio {
    pub fn new(over_amplification: bool) -> Audio {
        Audio { over_amplification, ..Audio::default() }
    }

    pub fn max_volume(&self) -> f32 {
        if self.over_amplification { LOUDEST } else { 1.0 }
    }

    /// The server is gone: nothing is known
    pub fn clear(&mut self) {
        *self = Audio::new(self.over_amplification);
    }

    pub fn set_server(&mut self, info: &RawServer) {
        self.available = true;
        self.server = info.name.clone();
        if !info.version.is_empty() && !self.server.contains(&info.version) {
            self.server = format!("{} {}", self.server, info.version).trim().to_string();
        }
        self.default_sink = info.default_sink.clone();
        self.default_source = info.default_source.clone();
    }

    pub fn set_sink(&mut self, info: RawDevice) {
        self.sinks.insert(info.index, info);
    }
    pub fn set_source(&mut self, info: RawDevice) {
        self.sources.insert(info.index, info);
    }
    pub fn set_stream(&mut self, info: RawStream) {
        self.streams.insert(info.index, info);
    }
    /// A card as the server has it now; what changed on it (a card seen the first time: nothing)
    pub fn set_card(&mut self, info: RawCard) -> CardEvents {
        let events = match self.cards.get(&info.index) {
            Some(before) => {
                let ids = |plugged: bool| model::jacks_changed(before, &info, plugged).into_iter().map(|port| model::port_id(&info.name, &port.name)).collect();
                CardEvents { plugged: ids(true), unplugged: ids(false), changes: model::card_changes(before, &info) }
            }
            None => CardEvents::default(),
        };
        self.cards.insert(info.index, info);
        events
    }
    pub fn remove_sink(&mut self, index: u32) {
        self.sinks.remove(&index);
    }
    pub fn remove_source(&mut self, index: u32) {
        self.sources.remove(&index);
    }
    pub fn remove_stream(&mut self, index: u32) {
        self.streams.remove(&index);
    }
    pub fn remove_card(&mut self, index: u32) {
        self.cards.remove(&index);
    }

    /// A volume the server took (before its event tells it): what later requests see at once
    pub fn took_sink_volume(&mut self, index: u32, volume: Vec<u32>) {
        if let Some(sink) = self.sinks.get_mut(&index) {
            sink.volume = volume;
        }
    }
    pub fn took_source_volume(&mut self, index: u32, volume: Vec<u32>) {
        if let Some(source) = self.sources.get_mut(&index) {
            source.volume = volume;
        }
    }
    pub fn took_stream_volume(&mut self, index: u32, volume: Vec<u32>) {
        if let Some(stream) = self.streams.get_mut(&index) {
            stream.volume = volume;
        }
    }

    /// The devices of one direction, as GNOME lists them: those of the cards' current profiles, and
    /// the cards' ports of other profiles (the laptop's speakers while its headphones' profile is
    /// on: chosen, the card switches back). Ports of "off" and "pro-audio" only are left out.
    fn devices(&self, output: bool) -> Vec<Device> {
        let default = if output { &self.default_sink } else { &self.default_source };
        let raws: Vec<&RawDevice> = if output {
            self.sinks.values().collect()
        } else {
            self.sources.values().filter(|s| s.monitor_of.is_none()).collect()
        };
        let mut covered = BTreeSet::new();
        let mut list = Vec::new();
        for raw in raws {
            let card = raw.card.and_then(|i| self.cards.get(&i));
            let name = card.map(|c| c.name.clone()).unwrap_or_default();
            let mut device = if output { model::output(raw, name, default) } else { model::input(raw, name, default).expect("not a monitor") };
            if let (Some(card), Some(port)) = (card, raw.active_port.as_ref()) {
                covered.insert((card.index, port.clone()));
                if let Some(card_port) = card.ports.iter().find(|p| &p.name == port) {
                    device.profiles = card_port.profiles.iter().filter(|p| model::usable_profile(p)).cloned().collect();
                    if !card_port.product.is_empty() {
                        device.origin = card_port.product.clone();
                    }
                }
            }
            list.push(device);
        }
        for card in self.cards.values() {
            for port in card.ports.iter().filter(|p| p.output == output) {
                if !covered.contains(&(card.index, port.name.clone())) && port.profiles.iter().any(|p| model::usable_profile(p)) {
                    list.push(model::port_device(card, port));
                }
            }
        }
        list
    }

    pub fn outputs(&self) -> Vec<Device> {
        self.devices(true)
    }

    pub fn inputs(&self) -> Vec<Device> {
        self.devices(false)
    }

    /// A card's port by a port id ("port:<card>:<port>")
    pub fn port(&self, id: &str) -> Option<(&RawCard, &CardPort)> {
        let (card, port) = model::parse_port_id(id)?;
        let card = self.cards.values().find(|c| c.name == card)?;
        Some((card, card.ports.iter().find(|p| p.name == port)?))
    }

    /// The device of the current profile that has a card's port (maybe not as its active one)
    pub fn device_with_port(&self, card: u32, port: &str, output: bool) -> Option<&RawDevice> {
        let mut devices: Box<dyn Iterator<Item = &RawDevice>> =
            if output { Box::new(self.sinks.values()) } else { Box::new(self.sources.values().filter(|s| s.monitor_of.is_none())) };
        devices.find(|d| d.card == Some(card) && d.ports.iter().any(|p| p.name == port))
    }

    /// The profile to switch a card to for a port: the usable one with it the card ranks highest,
    /// an available one first
    pub fn best_profile(card: &RawCard, port: &CardPort) -> Option<String> {
        card.profiles
            .iter()
            .filter(|p| model::usable_profile(&p.name) && port.profiles.contains(&p.name))
            .max_by_key(|p| (p.available, p.priority))
            .map(|p| p.name.clone())
    }

    pub fn streams(&self) -> Vec<Stream> {
        self.streams
            .values()
            .filter_map(|s| model::stream(s, self.sinks.get(&s.sink).map(|k| k.name.clone()).unwrap_or_default()))
            .collect()
    }

    pub fn cards(&self) -> Vec<Card> {
        self.cards.values().map(model::card).collect()
    }

    pub fn device(&self, id: &str) -> Option<Target<'_>> {
        if let Some(sink) = self.sinks.values().find(|s| s.name == id) {
            return Some(Target::Output(sink));
        }
        // An output's monitor is no input of the user's
        self.sources.values().find(|s| s.name == id && s.monitor_of.is_none()).map(Target::Input)
    }

    pub fn stream(&self, id: u32) -> Option<&RawStream> {
        self.streams.get(&id).filter(|s| model::stream(s, String::new()).is_some())
    }

    pub fn card(&self, name: &str) -> Option<&RawCard> {
        self.cards.values().find(|c| c.name == name)
    }

    pub fn default_output(&self) -> Option<&RawDevice> {
        self.sinks.values().find(|s| s.name == self.default_sink)
    }

    /// The default output or input as a choice to come back to: its card's port when it is a
    /// card's (the speakers' sink goes with their profile, their port stays), else its name
    pub fn default_choice(&self, output: bool) -> Option<String> {
        let device = if output {
            self.sinks.values().find(|s| s.name == self.default_sink)
        } else {
            self.sources.values().find(|s| s.name == self.default_source && s.monitor_of.is_none())
        }?;
        let card = device.card.and_then(|i| self.cards.get(&i));
        Some(match (card, device.active_port.as_ref()) {
            (Some(card), Some(port)) => model::port_id(&card.name, port),
            _ => device.name.clone(),
        })
    }

    /// Whether a choice (default_choice) can be made now: its device or its card's port is there,
    /// and not unplugged
    pub fn can_choose(&self, id: &str) -> bool {
        match self.port(id) {
            Some((_, port)) => port.available != model::Availability::No,
            None => self.device(id).is_some(),
        }
    }

    /// A card's own speakers (an output) or microphone (an input) as a port id: where the sound
    /// goes back to when headphones plugged in before Maia started are pulled out
    pub fn built_in_port(&self, card: &str, output: bool) -> Option<String> {
        let card = self.card(card)?;
        let wanted = if output { model::DeviceKind::Speakers } else { model::DeviceKind::Microphone };
        card.ports
            .iter()
            .filter(|p| p.output == output && p.available != model::Availability::No)
            .find(|p| model::kind(&card.props, &p.name, !p.output) == wanted)
            .map(|p| model::port_id(&card.name, &p.name))
    }

    /// The default output's volume after `steps` steps, on the steps' grid, within 0 and the
    /// loudest allowed
    pub fn stepped(&self, steps: i8) -> Option<f32> {
        let sink = self.default_output()?;
        let grid = (model::level(&sink.volume) / STEP).round();
        Some(((grid + f32::from(steps)) * STEP).clamp(0.0, self.max_volume()))
    }

    /// Volumes over 100 % (devices and streams), for when over-amplification is turned off
    pub fn too_loud(&self) -> (Vec<String>, Vec<u32>) {
        let devices = self.outputs().into_iter().chain(self.inputs()).filter(|d| d.volume > 1.0).map(|d| d.id).collect();
        let streams = self.streams().into_iter().filter(|s| s.volume > 1.0).map(|s| s.id).collect();
        (devices, streams)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::NORMAL;

    fn sink(index: u32, name: &str, level: u32) -> RawDevice {
        RawDevice { index, name: name.into(), volume: vec![level, level], ..Default::default() }
    }

    fn audio() -> Audio {
        let mut audio = Audio::new(false);
        audio.set_server(&RawServer {
            name: "PulseAudio (on PipeWire 1.6.2)".into(),
            version: "15.0.0".into(),
            default_sink: "speaker".into(),
            default_source: "mic".into(),
        });
        audio.set_sink(sink(1, "speaker", 45875));
        audio.set_sink(sink(2, "hdmi", NORMAL));
        audio.set_source(RawDevice { index: 3, name: "mic".into(), ..Default::default() });
        audio.set_source(RawDevice { index: 4, name: "speaker.monitor".into(), monitor_of: Some(1), ..Default::default() });
        audio
    }

    #[test]
    fn what_clients_see() {
        let audio = audio();
        assert!(audio.available);
        assert_eq!(audio.server, "PulseAudio (on PipeWire 1.6.2) 15.0.0");
        let outputs = audio.outputs();
        assert_eq!(outputs.len(), 2);
        assert!(outputs[0].is_default && !outputs[1].is_default);
        // The monitor is not an input
        assert_eq!(audio.inputs().iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), vec!["mic"]);
        assert!(matches!(audio.device("hdmi"), Some(Target::Output(_))));
        assert!(matches!(audio.device("mic"), Some(Target::Input(_))));
        assert!(audio.device("speaker.monitor").is_none());
        assert!(audio.device("nope").is_none());
    }

    #[test]
    fn the_volume_keys_step_on_a_grid() {
        let mut audio = audio();
        // 70 % (45875 / 65536): +1 → 75 %, -2 → 60 %
        assert_eq!(audio.stepped(1), Some(0.75));
        assert_eq!((audio.stepped(-2).unwrap() * 100.0).round(), 60.0);
        // Never over 100 % without over-amplification, never under 0
        audio.set_sink(sink(1, "speaker", NORMAL));
        assert_eq!(audio.stepped(3), Some(1.0));
        audio.over_amplification = true;
        assert_eq!(audio.stepped(3), Some(1.15));
        assert_eq!(audio.stepped(-100), Some(0.0));
    }

    /// A laptop like the user's (Intel SOF, UCM): the speakers in one profile, the headphones in
    /// another, the monitor's HDMI and the microphone in both
    fn sof(profile: &str, headphones_plugged: bool) -> Audio {
        use crate::model::{Availability, CardPort, Port, Profile};
        let speakers = "HiFi (HDMI1, Mic1, Speaker)";
        let headphones = "HiFi (HDMI1, Headphones, Mic1)";
        let port = |name: &str, output: bool, profiles: &[&str], available: Availability| CardPort {
            name: name.into(),
            description: name.trim_start_matches("[Out] ").trim_start_matches("[In] ").into(),
            available,
            output,
            profiles: profiles.iter().map(|p| p.to_string()).collect(),
            product: if name.contains("HDMI") { "DELL U2725QE".into() } else { String::new() },
            icon: String::new(),
        };
        let plugged = if headphones_plugged { Availability::Yes } else { Availability::No };
        let mut audio = Audio::new(false);
        audio.set_card(RawCard {
            index: 7,
            name: "alsa_card.sof".into(),
            profiles: vec![
                Profile { name: speakers.into(), description: speakers.into(), available: true, priority: 100 },
                Profile { name: headphones.into(), description: headphones.into(), available: headphones_plugged, priority: 200 },
                Profile { name: "pro-audio".into(), description: "Pro Audio".into(), available: true, priority: 1 },
                Profile { name: "off".into(), description: "Off".into(), available: true, priority: 0 },
            ],
            active_profile: Some(profile.into()),
            ports: vec![
                port("[Out] Speaker", true, &[speakers], Availability::Unknown),
                port("[Out] Headphones", true, &[headphones], plugged),
                port("[Out] HDMI1", true, &[speakers, headphones], Availability::Yes),
                port("[In] Mic1", false, &[speakers, headphones], Availability::Unknown),
            ],
            ..Default::default()
        });
        let sink = |index: u32, port: &str| RawDevice {
            index,
            name: format!("sink.{port}"),
            card: Some(7),
            ports: vec![Port { name: port.into(), description: port.into(), available: Availability::Unknown }],
            active_port: Some(port.into()),
            volume: vec![NORMAL],
            ..Default::default()
        };
        let in_profile = if profile == speakers { "[Out] Speaker" } else if profile == headphones { "[Out] Headphones" } else { "" };
        if !in_profile.is_empty() {
            audio.set_sink(sink(1, in_profile));
            audio.set_sink(sink(2, "[Out] HDMI1"));
            audio.set_source(RawDevice { card: Some(7), ..sink(3, "[In] Mic1") });
        } else {
            // pro-audio: raw devices with no ports
            audio.set_sink(RawDevice { index: 9, name: "pro-output-5".into(), card: Some(7), volume: vec![NORMAL], ..Default::default() });
        }
        audio.set_server(&RawServer { name: "PipeWire".into(), default_sink: format!("sink.{in_profile}"), ..Default::default() });
        audio
    }

    #[test]
    fn the_speakers_stay_while_the_headphones_profile_is_on() {
        let speakers = "HiFi (HDMI1, Mic1, Speaker)";
        let headphones = "HiFi (HDMI1, Headphones, Mic1)";
        // Speakers' profile, headphones not plugged: the speakers and the monitor, nothing else shown
        let audio = sof(speakers, false);
        let shown: Vec<_> = audio.outputs().into_iter().filter(|d| d.available).map(|d| (d.name, d.active)).collect();
        assert_eq!(shown, vec![("[Out] Speaker".to_string(), true), ("[Out] HDMI1".to_string(), true)]);
        // The monitor named by what is plugged in; the speakers in one profile only (no choice)
        let hdmi = audio.outputs().into_iter().find(|d| d.name == "[Out] HDMI1").unwrap();
        assert_eq!(hdmi.origin, "DELL U2725QE");
        assert_eq!(audio.outputs()[0].profiles, vec![speakers.to_string()]);
        // The microphone is in both (a "Configuration" to offer)
        assert_eq!(audio.inputs()[0].profiles.len(), 2);

        // Headphones plugged in, their profile not on yet: a port of another profile, to choose
        let audio = sof(speakers, true);
        let port = audio.outputs().into_iter().find(|d| d.id == "port:alsa_card.sof:[Out] Headphones").unwrap();
        assert!(port.available && !port.active && !port.is_default);
        let (card, card_port) = audio.port(&port.id).unwrap();
        assert_eq!(Audio::best_profile(card, card_port).as_deref(), Some(headphones));

        // The headphones' profile on, then unplugged: the laptop's speakers are still there, to choose
        let audio = sof(headphones, false);
        let outputs = audio.outputs();
        let speaker = outputs.iter().find(|d| d.id == "port:alsa_card.sof:[Out] Speaker").unwrap();
        assert!(speaker.available && !speaker.active);
        let (card, card_port) = audio.port(&speaker.id).unwrap();
        assert_eq!(Audio::best_profile(card, card_port).as_deref(), Some(speakers));
        assert!(audio.device_with_port(7, "[Out] Speaker", true).is_none());
        assert!(audio.device_with_port(7, "[Out] HDMI1", true).is_some());

        // pro-audio on (its raw devices): every port of the usable profiles to go back to
        let audio = sof("pro-audio", false);
        let ids: Vec<_> = audio.outputs().into_iter().filter(|d| d.available).map(|d| d.id).collect();
        assert_eq!(ids, vec!["pro-output-5", "port:alsa_card.sof:[Out] Speaker", "port:alsa_card.sof:[Out] HDMI1"]);
    }

    #[test]
    fn too_loud_when_over_amplification_goes() {
        let mut audio = audio();
        audio.took_sink_volume(2, vec![NORMAL * 5 / 4, NORMAL]);
        assert_eq!(audio.too_loud().0, vec!["hdmi".to_string()]);
        audio.clear();
        assert!(!audio.available && audio.outputs().is_empty());
    }
}
