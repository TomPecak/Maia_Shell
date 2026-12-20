//! The sound as clients see it, made from what the sound server reports (pure functions, tested on
//! their own): a device's kind, names and availability, a stream's application, volumes.
//!
//! The server's objects come as owned copies (`Raw*`, made by pulse.rs from libpulse's), so that
//! this and audio.rs depend on no sound library.

use std::collections::BTreeMap;

/// The server's 100 %
pub const NORMAL: u32 = 0x10000;

/// The properties the service reads ("device.bus", "application.name", …)
pub type Props = BTreeMap<String, String>;

pub fn prop<'a>(props: &'a Props, key: &str) -> &'a str {
    props.get(key).map(String::as_str).unwrap_or("")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Availability {
    #[default]
    Unknown,
    No,
    Yes,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Port {
    pub name: String,
    pub description: String,
    pub available: Availability,
}

/// An output (sink) or an input (source)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RawDevice {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub props: Props,
    pub ports: Vec<Port>,
    /// The active port's name
    pub active_port: Option<String>,
    /// Per channel, NORMAL is 100 %
    pub volume: Vec<u32>,
    pub muted: bool,
    pub card: Option<u32>,
    /// A source that is an output's monitor (not a microphone)
    pub monitor_of: Option<u32>,
}

/// An application that plays (sink input)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RawStream {
    pub index: u32,
    pub name: String,
    pub sink: u32,
    pub volume: Vec<u32>,
    pub muted: bool,
    pub corked: bool,
    pub props: Props,
}

/// A card's port (a jack, the speakers, an HDMI connection), in whichever profiles it is
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CardPort {
    pub name: String,
    pub description: String,
    pub available: Availability,
    pub output: bool,
    /// The profiles it is in (by name)
    pub profiles: Vec<String>,
    /// What is plugged into it, when it knows ("DELL U2725QE" on an HDMI port)
    pub product: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct RawCard {
    pub index: u32,
    pub name: String,
    pub props: Props,
    pub profiles: Vec<Profile>,
    pub active_profile: Option<String>,
    pub ports: Vec<CardPort>,
}

/// Profiles a user chooses among: not "off" (no sound at all) nor "pro-audio" (the raw devices,
/// for professional audio programs), as GNOME
pub fn usable_profile(name: &str) -> bool {
    name != "off" && name != "pro-audio"
}

/// The id of a card's port that no device of the current profile has: chosen, the card switches
/// to a profile with it
pub fn port_id(card: &str, port: &str) -> String {
    format!("port:{card}:{port}")
}

/// The jacks of a card something was just plugged into (`plugged`) or pulled out of: its
/// headphones' and headsets' ports that were not available and now are (or the other way round),
/// the outputs first. Not a monitor's HDMI port nor a USB or Bluetooth device: those never take the
/// sound by themselves. Only a change counts: a jack that was already in use when the card was
/// first seen is not one.
pub fn jacks_changed<'a>(before: &RawCard, now: &'a RawCard, plugged: bool) -> Vec<&'a CardPort> {
    if prop(&now.props, "device.bus") == "bluetooth" {
        return Vec::new();
    }
    let (from, to) = if plugged { (Availability::No, Availability::Yes) } else { (Availability::Yes, Availability::No) };
    let mut jacks: Vec<&CardPort> = now
        .ports
        .iter()
        .filter(|port| {
            let name = port.name.to_lowercase();
            (name.contains("headphone") || name.contains("headset"))
                && port.available == to
                && before.ports.iter().any(|was| was.name == port.name && was.available == from)
        })
        .collect();
    jacks.sort_by_key(|port| !port.output);
    jacks
}

/// What changed on a card, in words for the log: its profile, its ports' availability
pub fn card_changes(before: &RawCard, now: &RawCard) -> Vec<String> {
    let mut changes = Vec::new();
    if before.active_profile != now.active_profile {
        changes.push(format!(
            "profile {:?} -> {:?}",
            before.active_profile.as_deref().unwrap_or(""),
            now.active_profile.as_deref().unwrap_or("")
        ));
    }
    for port in &now.ports {
        if let Some(was) = before.ports.iter().find(|was| was.name == port.name)
            && was.available != port.available
        {
            changes.push(format!("port {:?} {:?} -> {:?}", port.name, was.available, port.available));
        }
    }
    changes
}

/// A port id's card and port
pub fn parse_port_id(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("port:")?;
    // A card's name has no ':' (alsa_card.pci-…, bluez_card.…); a port's may
    rest.split_once(':')
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct RawServer {
    pub name: String,
    pub version: String,
    pub default_sink: String,
    pub default_source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    Speakers,
    Headphones,
    Headset,
    Hdmi,
    Usb,
    Bluetooth,
    Microphone,
    LineIn,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub index: u32,
    pub id: String,
    pub name: String,
    pub origin: String,
    pub kind: DeviceKind,
    pub available: bool,
    pub volume: f32,
    pub muted: bool,
    pub is_default: bool,
    pub card: String,
    /// A device of the current profile; false: a port of another profile (choosing it switches)
    pub active: bool,
    /// The usable profiles its port is in (more than one: a "Configuration" to choose)
    pub profiles: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub id: u32,
    pub app_name: String,
    pub app_id: String,
    pub icon_name: String,
    pub binary: String,
    pub title: String,
    pub device: String,
    pub volume: f32,
    pub muted: bool,
    pub paused: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub available: bool,
    pub priority: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub profiles: Vec<Profile>,
    pub active_profile: String,
}

/// A volume as a fraction of 100 %: the loudest channel
pub fn level(volume: &[u32]) -> f32 {
    volume.iter().copied().max().unwrap_or(0) as f32 / NORMAL as f32
}

/// `current` brought to `level`, the balance between its channels kept (every channel at it when
/// silent: as libpulse's pa_cvolume_scale)
pub fn scaled(current: &[u32], level: f32) -> Vec<u32> {
    let target = u64::from((level.max(0.0) * NORMAL as f32).round() as u32);
    let loudest = u64::from(current.iter().copied().max().unwrap_or(0));
    if loudest == 0 {
        return vec![target as u32; current.len().max(1)];
    }
    current.iter().map(|&v| (u64::from(v) * target / loudest).min(u64::from(u32::MAX)) as u32).collect()
}

/// What a device is, from its bus, form factor, icon and port
pub fn kind(props: &Props, port_name: &str, input: bool) -> DeviceKind {
    let bus = prop(props, "device.bus");
    let form = prop(props, "device.form_factor");
    let icon = prop(props, "device.icon_name");
    let port = port_name.to_lowercase();
    if bus == "bluetooth" {
        return DeviceKind::Bluetooth;
    }
    if form == "headset" || form == "handset" || form == "hands-free" || port.contains("headset") {
        return DeviceKind::Headset;
    }
    if form == "headphone" || port.contains("headphone") {
        return DeviceKind::Headphones;
    }
    if port.contains("hdmi") || port.contains("displayport") || icon == "video-display" || form == "tv" {
        return DeviceKind::Hdmi;
    }
    if bus == "usb" {
        return DeviceKind::Usb;
    }
    if input {
        return if port.contains("line") { DeviceKind::LineIn } else { DeviceKind::Microphone };
    }
    if form == "speaker" || form == "internal" || port.contains("speaker") || port.contains("analog-output") {
        return DeviceKind::Speakers;
    }
    DeviceKind::Other
}

/// A device. Its name is its active port's ("Speaker"), else its own description without its
/// product; its origin its product ("Raptor Lake-P/U/H cAVS"). Unavailable when its active port
/// says nothing is plugged in.
fn device(raw: &RawDevice, card: String, input: bool, default: &str) -> Device {
    let port = raw.active_port.as_ref().and_then(|name| raw.ports.iter().find(|p| &p.name == name));
    let origin = [prop(&raw.props, "device.product.name"), prop(&raw.props, "device.description")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default()
        .to_string();
    let name = port.map(|p| p.description.clone()).filter(|d| !d.is_empty()).unwrap_or_else(|| {
        raw.description.strip_prefix(&origin).map(str::trim).filter(|d| !d.is_empty()).unwrap_or(&raw.description).to_string()
    });
    Device {
        index: raw.index,
        id: raw.name.clone(),
        kind: kind(&raw.props, port.map(|p| p.name.as_str()).unwrap_or(""), input),
        available: port.map(|p| p.available != Availability::No).unwrap_or(true),
        volume: level(&raw.volume),
        muted: raw.muted,
        is_default: raw.name == default,
        card,
        active: true,
        profiles: Vec::new(),
        name,
        origin,
    }
}

/// A port of a card that no device of the current profile has (a port of another profile)
pub fn port_device(card: &RawCard, port: &CardPort) -> Device {
    let mut props = card.props.clone();
    if !port.icon.is_empty() {
        props.insert("device.icon_name".into(), port.icon.clone());
    }
    let origin = [port.product.as_str(), prop(&card.props, "device.product.name"), prop(&card.props, "device.description")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default()
        .to_string();
    Device {
        index: card.index,
        id: port_id(&card.name, &port.name),
        name: if port.description.is_empty() { port.name.clone() } else { port.description.clone() },
        origin,
        kind: kind(&props, &port.name, !port.output),
        available: port.available != Availability::No,
        volume: 0.0,
        muted: false,
        is_default: false,
        card: card.name.clone(),
        active: false,
        profiles: port.profiles.iter().filter(|p| usable_profile(p)).cloned().collect(),
    }
}

pub fn output(sink: &RawDevice, card: String, default: &str) -> Device {
    device(sink, card, false, default)
}

/// None for an output's monitor (not a microphone)
pub fn input(source: &RawDevice, card: String, default: &str) -> Option<Device> {
    source.monitor_of.is_none().then(|| device(source, card, true, default))
}

/// None for the system's event sounds (they are not an application that plays)
pub fn stream(raw: &RawStream, device: String) -> Option<Stream> {
    if prop(&raw.props, "media.role") == "event" {
        return None;
    }
    let first = |values: [&str; 2]| values.into_iter().find(|s| !s.is_empty()).unwrap_or_default().to_string();
    Some(Stream {
        id: raw.index,
        app_name: first([prop(&raw.props, "application.name"), &raw.name]),
        app_id: prop(&raw.props, "application.id").to_string(),
        icon_name: prop(&raw.props, "application.icon_name").to_string(),
        binary: prop(&raw.props, "application.process.binary").to_string(),
        title: first([prop(&raw.props, "media.name"), &raw.name]),
        device,
        volume: level(&raw.volume),
        muted: raw.muted,
        paused: raw.corked,
    })
}

pub fn card(raw: &RawCard) -> Card {
    let description = [prop(&raw.props, "device.description"), &raw.name].into_iter().find(|s| !s.is_empty()).unwrap_or_default().to_string();
    Card {
        index: raw.index,
        name: raw.name.clone(),
        description,
        profiles: raw.profiles.clone(),
        active_profile: raw.active_profile.clone().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props(pairs: &[(&str, &str)]) -> Props {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn kinds() {
        let pci = |icon: &str| props(&[("device.bus", "pci"), ("device.icon_name", icon)]);
        // The ports of an Intel SOF laptop (the user's)
        assert_eq!(kind(&pci("audio-speakers"), "[Out] Speaker", false), DeviceKind::Speakers);
        assert_eq!(kind(&pci("video-display"), "[Out] HDMI1", false), DeviceKind::Hdmi);
        assert_eq!(kind(&pci("audio-card"), "[Out] Headphones", false), DeviceKind::Headphones);
        assert_eq!(kind(&pci("audio-input-microphone"), "[In] Mic1", true), DeviceKind::Microphone);
        assert_eq!(kind(&pci("audio-card"), "analog-input-linein", true), DeviceKind::LineIn);
        // A Bluetooth headset, a USB headset, a USB DAC
        assert_eq!(kind(&props(&[("device.bus", "bluetooth"), ("device.form_factor", "headphone")]), "headphone-output", false), DeviceKind::Bluetooth);
        assert_eq!(kind(&props(&[("device.bus", "usb"), ("device.form_factor", "headset")]), "analog-output", false), DeviceKind::Headset);
        assert_eq!(kind(&props(&[("device.bus", "usb")]), "analog-output", false), DeviceKind::Usb);
        assert_eq!(kind(&Props::new(), "", false), DeviceKind::Other);
    }

    #[test]
    fn a_jack_plugged_in() {
        let port = |name: &str, output: bool, available: Availability| CardPort {
            name: name.into(),
            output,
            available,
            ..Default::default()
        };
        let card = |headphones: Availability, mic: Availability, hdmi: Availability| RawCard {
            name: "alsa_card.pci".into(),
            props: props(&[("device.bus", "pci")]),
            ports: vec![
                port("[Out] Speaker", true, Availability::Unknown),
                port("[In] Headset Mic", false, mic),
                port("[Out] Headphones", true, headphones),
                port("[Out] HDMI1", true, hdmi),
            ],
            ..Default::default()
        };
        let names = |ports: Vec<&CardPort>| ports.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let plugged_jacks = |before: &RawCard, now: &RawCard| names(jacks_changed(before, now, true));
        use Availability::{No, Unknown, Yes};

        // Headphones with a microphone plugged in: both, the output first
        let unplugged = card(No, No, No);
        assert_eq!(plugged_jacks(&unplugged, &card(Yes, Yes, No)), ["[Out] Headphones", "[In] Headset Mic"]);
        // … and pulled out
        assert_eq!(names(jacks_changed(&card(Yes, Yes, Yes), &card(No, No, Yes), false)), ["[Out] Headphones", "[In] Headset Mic"]);
        assert!(jacks_changed(&card(Yes, Yes, Yes), &card(Yes, Yes, No), false).is_empty());
        // A monitor plugged in takes nothing
        assert!(plugged_jacks(&unplugged, &card(No, No, Yes)).is_empty());
        // Nothing changed, unplugged, or not known before: no plug
        assert!(plugged_jacks(&card(Yes, No, No), &card(Yes, No, No)).is_empty());
        assert!(plugged_jacks(&card(Yes, No, No), &unplugged).is_empty());
        assert!(plugged_jacks(&card(Unknown, No, No), &card(Yes, No, No)).is_empty());
        // A card seen the first time (no ports before)
        assert!(plugged_jacks(&RawCard::default(), &card(Yes, No, No)).is_empty());
        // A Bluetooth card's ports come and go with its profile, they are no jacks
        let mut bluetooth = card(Yes, No, No);
        bluetooth.props = props(&[("device.bus", "bluetooth")]);
        assert!(plugged_jacks(&unplugged, &bluetooth).is_empty());
    }

    #[test]
    fn volumes_keep_the_balance() {
        assert_eq!(level(&[NORMAL / 2, NORMAL]), 1.0);
        assert_eq!(level(&[]), 0.0);
        // Left at half of the right: still so at 50 %
        assert_eq!(scaled(&[NORMAL / 2, NORMAL], 0.5), vec![NORMAL / 4, NORMAL / 2]);
        // From silence: every channel
        assert_eq!(scaled(&[0, 0], 0.8), vec![52429, 52429]);
        assert_eq!(scaled(&[], 1.0), vec![NORMAL]);
        // Over 100 %, and never under 0
        assert_eq!(level(&scaled(&[NORMAL], 1.5)), 1.5);
        assert_eq!(level(&scaled(&[NORMAL], -1.0)), 0.0);
    }

    fn hdmi(available: Availability) -> RawDevice {
        RawDevice {
            index: 57,
            name: "alsa_output.pci.HiFi__HDMI1__sink".into(),
            description: "Raptor Lake-P/U/H cAVS HDMI / DisplayPort 1 Output".into(),
            props: props(&[("device.bus", "pci"), ("device.icon_name", "video-display"), ("device.product.name", "Raptor Lake-P/U/H cAVS")]),
            ports: vec![Port { name: "[Out] HDMI1".into(), description: "HDMI / DisplayPort 1 Output".into(), available }],
            active_port: Some("[Out] HDMI1".into()),
            volume: vec![NORMAL, NORMAL],
            ..Default::default()
        }
    }

    #[test]
    fn a_device_from_a_sink() {
        let d = output(&hdmi(Availability::Yes), "alsa_card.pci".into(), "alsa_output.pci.HiFi__Speaker__sink");
        assert_eq!((d.name.as_str(), d.origin.as_str(), d.kind, d.available, d.is_default), ("HDMI / DisplayPort 1 Output", "Raptor Lake-P/U/H cAVS", DeviceKind::Hdmi, true, false));
        // No monitor plugged in: not available
        assert!(!output(&hdmi(Availability::No), String::new(), "").available);
        // No port: the description without its product
        let mut sink = hdmi(Availability::Yes);
        sink.ports.clear();
        sink.active_port = None;
        let d = output(&sink, String::new(), "alsa_output.pci.HiFi__HDMI1__sink");
        assert_eq!(d.name, "HDMI / DisplayPort 1 Output");
        assert!(d.available && d.is_default);
    }

    #[test]
    fn monitors_and_event_sounds_are_left_out() {
        let monitor = RawDevice { monitor_of: Some(57), ..Default::default() };
        assert!(input(&monitor, String::new(), "").is_none());
        let event = RawStream { props: props(&[("media.role", "event")]), ..Default::default() };
        assert!(stream(&event, String::new()).is_none());
        let firefox = RawStream {
            index: 9,
            name: "AudioStream".into(),
            props: props(&[("application.name", "Firefox"), ("application.process.binary", "firefox"), ("media.name", "Lofi radio")]),
            corked: true,
            ..Default::default()
        };
        let s = stream(&firefox, "speakers".into()).unwrap();
        assert_eq!((s.app_name.as_str(), s.binary.as_str(), s.title.as_str(), s.paused), ("Firefox", "firefox", "Lofi radio", true));
    }
}
