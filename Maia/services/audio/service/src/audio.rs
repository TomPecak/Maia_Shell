//! What the service knows of the sound server: its devices, streams and cards as the server reports
//! them (kept whole, by the server's index), the default devices, and Maia's own setting
//! (over-amplification). Clients get it as model.rs makes it.

use std::collections::BTreeMap;

use pulseaudio::protocol;

use crate::model::{self, Card, Device, Stream};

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
    sinks: BTreeMap<u32, protocol::SinkInfo>,
    sources: BTreeMap<u32, protocol::SourceInfo>,
    streams: BTreeMap<u32, protocol::SinkInputInfo>,
    cards: BTreeMap<u32, protocol::CardInfo>,
    pub over_amplification: bool,
}

/// What a client asks about: a device of either kind
pub enum Target<'a> {
    Output(&'a protocol::SinkInfo),
    Input(&'a protocol::SourceInfo),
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

    pub fn set_server(&mut self, info: &protocol::ServerInfo) {
        self.available = true;
        let text = |v: &Option<std::ffi::CString>| v.as_deref().map(model::text).unwrap_or_default();
        self.server = text(&info.server_name);
        let version = text(&info.server_version);
        if !version.is_empty() && !self.server.contains(&version) {
            self.server = format!("{} {version}", self.server).trim().to_string();
        }
        self.default_sink = text(&info.default_sink_name);
        self.default_source = text(&info.default_source_name);
    }

    pub fn set_sink(&mut self, info: protocol::SinkInfo) {
        self.sinks.insert(info.index, info);
    }
    pub fn set_source(&mut self, info: protocol::SourceInfo) {
        self.sources.insert(info.index, info);
    }
    pub fn set_stream(&mut self, info: protocol::SinkInputInfo) {
        self.streams.insert(info.index, info);
    }
    pub fn set_card(&mut self, info: protocol::CardInfo) {
        self.cards.insert(info.index, info);
    }
    /// A volume the server took (before its event tells it): what later requests see at once
    pub fn took_sink_volume(&mut self, index: u32, volume: protocol::ChannelVolume) {
        if let Some(sink) = self.sinks.get_mut(&index) {
            sink.cvolume = volume;
        }
    }
    pub fn took_source_volume(&mut self, index: u32, volume: protocol::ChannelVolume) {
        if let Some(source) = self.sources.get_mut(&index) {
            source.cvolume = volume;
        }
    }
    pub fn took_stream_volume(&mut self, index: u32, volume: protocol::ChannelVolume) {
        if let Some(stream) = self.streams.get_mut(&index) {
            stream.cvolume = volume;
        }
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

    fn card_name(&self, index: Option<u32>) -> String {
        index.and_then(|i| self.cards.get(&i)).map(|c| model::text(&c.name)).unwrap_or_default()
    }

    pub fn outputs(&self) -> Vec<Device> {
        self.sinks.values().map(|s| model::output(s, self.card_name(s.card_index), &self.default_sink)).collect()
    }

    pub fn inputs(&self) -> Vec<Device> {
        self.sources.values().filter_map(|s| model::input(s, self.card_name(s.card_index), &self.default_source)).collect()
    }

    pub fn streams(&self) -> Vec<Stream> {
        self.streams
            .values()
            .filter_map(|s| model::stream(s, self.sinks.get(&s.sink_index).map(|k| model::text(&k.name)).unwrap_or_default()))
            .collect()
    }

    pub fn cards(&self) -> Vec<Card> {
        self.cards.values().map(model::card).collect()
    }

    pub fn device(&self, id: &str) -> Option<Target<'_>> {
        if let Some(sink) = self.sinks.values().find(|s| s.name.to_bytes() == id.as_bytes()) {
            return Some(Target::Output(sink));
        }
        // An output's monitor is no input of the user's
        self.sources
            .values()
            .find(|s| s.name.to_bytes() == id.as_bytes() && s.monitor_of_sink_index.is_none())
            .map(Target::Input)
    }

    pub fn stream(&self, id: u32) -> Option<&protocol::SinkInputInfo> {
        self.streams.get(&id).filter(|s| model::stream(s, String::new()).is_some())
    }

    pub fn card(&self, name: &str) -> Option<&protocol::CardInfo> {
        self.cards.values().find(|c| c.name.to_bytes() == name.as_bytes())
    }

    pub fn default_output(&self) -> Option<&protocol::SinkInfo> {
        self.sinks.values().find(|s| s.name.to_bytes() == self.default_sink.as_bytes())
    }

    /// The default output's volume after `steps` steps, on the steps' grid, within 0 and the
    /// loudest allowed
    pub fn stepped(&self, steps: i8) -> Option<f32> {
        let sink = self.default_output()?;
        let now = model::level(&sink.cvolume);
        let grid = (now / STEP).round();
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
    use pulseaudio::protocol::{ChannelVolume, Volume};
    use std::ffi::CString;

    fn sink(index: u32, name: &str, level: u32) -> protocol::SinkInfo {
        let mut volume = ChannelVolume::empty();
        volume.push(Volume::from_u32_clamped(level));
        volume.push(Volume::from_u32_clamped(level));
        protocol::SinkInfo { index, name: CString::new(name).unwrap(), cvolume: volume, ..Default::default() }
    }

    fn audio() -> Audio {
        let mut audio = Audio::new(false);
        audio.set_server(&protocol::ServerInfo {
            server_name: Some(CString::new("PulseAudio (on PipeWire 1.6.2)").unwrap()),
            server_version: Some(CString::new("15.0.0").unwrap()),
            default_sink_name: Some(CString::new("speaker").unwrap()),
            default_source_name: Some(CString::new("mic").unwrap()),
            ..Default::default()
        });
        audio.set_sink(sink(1, "speaker", 45875));
        audio.set_sink(sink(2, "hdmi", model::NORMAL));
        audio.set_source(protocol::SourceInfo { index: 3, name: CString::new("mic").unwrap(), ..Default::default() });
        audio.set_source(protocol::SourceInfo { index: 4, name: CString::new("speaker.monitor").unwrap(), monitor_of_sink_index: Some(1), ..Default::default() });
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
        audio.set_sink(sink(1, "speaker", model::NORMAL));
        assert_eq!(audio.stepped(3), Some(1.0));
        audio.over_amplification = true;
        assert_eq!(audio.stepped(3), Some(1.15));
        assert_eq!(audio.stepped(-100), Some(0.0));
    }

    #[test]
    fn too_loud_when_over_amplification_goes() {
        let mut audio = audio();
        audio.set_sink(sink(2, "hdmi", model::NORMAL * 5 / 4));
        assert_eq!(audio.too_loud().0, vec!["hdmi".to_string()]);
        audio.clear();
        assert!(!audio.available && audio.outputs().is_empty());
    }
}
