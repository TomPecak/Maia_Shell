//! What the service knows of the sound server: its devices, streams and cards as the server reports
//! them (owned copies, by the server's index), the default devices, and Maia's own setting
//! (over-amplification). Clients get it as model.rs makes it.

use std::collections::BTreeMap;

use crate::model::{self, Card, Device, RawCard, RawDevice, RawServer, RawStream, Stream};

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
    pub fn set_card(&mut self, info: RawCard) {
        self.cards.insert(info.index, info);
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

    fn card_name(&self, index: Option<u32>) -> String {
        index.and_then(|i| self.cards.get(&i)).map(|c| c.name.clone()).unwrap_or_default()
    }

    pub fn outputs(&self) -> Vec<Device> {
        self.sinks.values().map(|s| model::output(s, self.card_name(s.card), &self.default_sink)).collect()
    }

    pub fn inputs(&self) -> Vec<Device> {
        self.sources.values().filter_map(|s| model::input(s, self.card_name(s.card), &self.default_source)).collect()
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

    #[test]
    fn too_loud_when_over_amplification_goes() {
        let mut audio = audio();
        audio.took_sink_volume(2, vec![NORMAL * 5 / 4, NORMAL]);
        assert_eq!(audio.too_loud().0, vec!["hdmi".to_string()]);
        audio.clear();
        assert!(!audio.available && audio.outputs().is_empty());
    }
}
