//! The sound as clients see it, made from what the sound server reports (pure functions, tested on
//! their own): a device's kind, names and availability, a stream's application, volumes.

use pulseaudio::protocol::{self, ChannelVolume, Prop, Props, Volume};

/// The server's 100 %
pub const NORMAL: u32 = 0x10000;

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
    pub channels: u8,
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
    pub channels: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub available: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub index: u32,
    pub name: String,
    pub description: String,
    pub profiles: Vec<Profile>,
    pub active_profile: String,
}

pub fn text(value: &std::ffi::CStr) -> String {
    value.to_string_lossy().into_owned()
}

pub fn prop(props: &Props, key: Prop) -> String {
    props.get(key).map(|v| String::from_utf8_lossy(v).trim_end_matches('\0').to_string()).unwrap_or_default()
}

/// A volume as a fraction of 100 %: the loudest channel
pub fn level(volume: &ChannelVolume) -> f32 {
    let loudest = volume.channels().iter().map(Volume::as_u32).max().unwrap_or(0);
    loudest as f32 / NORMAL as f32
}

/// `current` brought to `level`, the balance between its channels kept (all channels at it when
/// silent); `channels` when there is no current volume
pub fn scaled(current: &ChannelVolume, channels: u8, level: f32) -> ChannelVolume {
    let target = (level.max(0.0) * NORMAL as f32).round() as u64;
    let loudest = current.channels().iter().map(Volume::as_u32).max().unwrap_or(0) as u64;
    let mut volume = ChannelVolume::empty();
    if loudest == 0 {
        for _ in 0..channels.max(1) {
            volume.push(Volume::from_u32_clamped(target as u32));
        }
        return volume;
    }
    for channel in current.channels() {
        let value = u64::from(channel.as_u32()) * target / loudest;
        volume.push(Volume::from_u32_clamped(value.min(u64::from(u32::MAX)) as u32));
    }
    volume
}

/// What a device is, from its bus, form factor, icon and port
pub fn kind(props: &Props, port_name: &str, input: bool) -> DeviceKind {
    let bus = prop(props, Prop::DeviceBus);
    let form = prop(props, Prop::DeviceFormFactor);
    let icon = prop(props, Prop::DeviceIconName);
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

/// A device from its ports and properties. Its name is its active port's ("Speaker"), else its
/// own description; its origin its product ("Raptor Lake-P/U/H cAVS"). Unavailable when its
/// active port says nothing is plugged in.
#[allow(clippy::too_many_arguments)]
fn device(
    index: u32,
    id: &std::ffi::CStr,
    description: Option<&std::ffi::CString>,
    props: &Props,
    ports: &[protocol::port_info::PortInfo],
    active_port: usize,
    volume: &ChannelVolume,
    muted: bool,
    card: String,
    channels: u8,
    input: bool,
    default: &str,
) -> Device {
    let id = text(id);
    let port = ports.get(active_port);
    let description = description.map(|d| text(d)).unwrap_or_default();
    let origin = [prop(props, Prop::DeviceProductName), prop(props, Prop::DeviceDescription)]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let name = port
        .and_then(|p| p.description.as_ref().map(|d| text(d)))
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| description.strip_prefix(&origin).map(str::trim).filter(|d| !d.is_empty()).unwrap_or(&description).to_string());
    Device {
        index,
        kind: kind(props, &port.map(|p| text(&p.name)).unwrap_or_default(), input),
        available: port.map(|p| p.available != protocol::port_info::PortAvailable::No).unwrap_or(true),
        volume: level(volume),
        muted,
        is_default: id == default,
        card,
        channels,
        name,
        origin,
        id,
    }
}

pub fn output(sink: &protocol::SinkInfo, card: String, default: &str) -> Device {
    device(
        sink.index,
        &sink.name,
        sink.description.as_ref(),
        &sink.props,
        &sink.ports,
        sink.active_port,
        &sink.cvolume,
        sink.muted,
        card,
        sink.channel_map.num_channels(),
        false,
        default,
    )
}

/// None for an output's monitor (not a microphone)
pub fn input(source: &protocol::SourceInfo, card: String, default: &str) -> Option<Device> {
    if source.monitor_of_sink_index.is_some() {
        return None;
    }
    Some(device(
        source.index,
        &source.name,
        source.description.as_ref(),
        &source.props,
        &source.ports,
        source.active_port,
        &source.cvolume,
        source.muted,
        card,
        source.channel_map.num_channels(),
        true,
        default,
    ))
}

/// None for the system's event sounds (they are not an application that plays)
pub fn stream(input: &protocol::SinkInputInfo, device: String) -> Option<Stream> {
    if prop(&input.props, Prop::MediaRole) == "event" {
        return None;
    }
    let app_name = [prop(&input.props, Prop::ApplicationName), text(&input.name)].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    Some(Stream {
        id: input.index,
        app_name,
        app_id: prop(&input.props, Prop::ApplicationId),
        icon_name: prop(&input.props, Prop::ApplicationIconName),
        binary: prop(&input.props, Prop::ApplicationProcessBinary),
        title: [prop(&input.props, Prop::MediaName), text(&input.name)].into_iter().find(|s| !s.is_empty()).unwrap_or_default(),
        device,
        volume: level(&input.cvolume),
        muted: input.muted,
        paused: input.corked,
        channels: input.channel_map.num_channels(),
    })
}

pub fn card(info: &protocol::CardInfo) -> Card {
    let description = [prop(&info.props, Prop::DeviceDescription), text(&info.name)].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    Card {
        index: info.index,
        name: text(&info.name),
        description,
        profiles: info
            .profiles
            .iter()
            .map(|p| Profile {
                name: text(&p.name),
                description: p.description.as_ref().map(|d| text(d)).filter(|d| !d.is_empty()).unwrap_or_else(|| text(&p.name)),
                available: p.available != 0,
            })
            .collect(),
        active_profile: info.active_profile.as_ref().map(|p| text(p)).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    fn props(pairs: &[(Prop, &str)]) -> Props {
        let mut props = Props::new();
        for (key, value) in pairs {
            props.set(*key, CString::new(*value).unwrap());
        }
        props
    }

    fn volume(values: &[u32]) -> ChannelVolume {
        let mut v = ChannelVolume::empty();
        for value in values {
            v.push(Volume::from_u32_clamped(*value));
        }
        v
    }

    #[test]
    fn kinds() {
        let pci = |icon: &str| props(&[(Prop::DeviceBus, "pci"), (Prop::DeviceIconName, icon)]);
        // The ports of an Intel SOF laptop (the user's)
        assert_eq!(kind(&pci("audio-speakers"), "[Out] Speaker", false), DeviceKind::Speakers);
        assert_eq!(kind(&pci("video-display"), "[Out] HDMI1", false), DeviceKind::Hdmi);
        assert_eq!(kind(&pci("audio-card"), "[Out] Headphones", false), DeviceKind::Headphones);
        assert_eq!(kind(&pci("audio-input-microphone"), "[In] Mic1", true), DeviceKind::Microphone);
        assert_eq!(kind(&pci("audio-card"), "analog-input-linein", true), DeviceKind::LineIn);
        // A Bluetooth headset, a USB headset, a USB DAC
        assert_eq!(kind(&props(&[(Prop::DeviceBus, "bluetooth"), (Prop::DeviceFormFactor, "headphone")]), "headphone-output", false), DeviceKind::Bluetooth);
        assert_eq!(kind(&props(&[(Prop::DeviceBus, "usb"), (Prop::DeviceFormFactor, "headset")]), "analog-output", false), DeviceKind::Headset);
        assert_eq!(kind(&props(&[(Prop::DeviceBus, "usb")]), "analog-output", false), DeviceKind::Usb);
        assert_eq!(kind(&Props::new(), "", false), DeviceKind::Other);
    }

    #[test]
    fn volumes_keep_the_balance() {
        assert_eq!(level(&volume(&[NORMAL / 2, NORMAL])), 1.0);
        assert_eq!(level(&volume(&[])), 0.0);
        // Left at half of the right: still so at 50 %
        let v = scaled(&volume(&[NORMAL / 2, NORMAL]), 2, 0.5);
        assert_eq!(v.channels().iter().map(Volume::as_u32).collect::<Vec<_>>(), vec![NORMAL / 4, NORMAL / 2]);
        // From silence: every channel
        let v = scaled(&volume(&[0, 0]), 2, 0.8);
        assert_eq!(v.channels().iter().map(Volume::as_u32).collect::<Vec<_>>(), vec![52429, 52429]);
        let v = scaled(&ChannelVolume::empty(), 2, 1.0);
        assert_eq!(v.channels().len(), 2);
        // Over 100 %, and never under 0
        assert_eq!(level(&scaled(&volume(&[NORMAL]), 1, 1.5)), 1.5);
        assert_eq!(level(&scaled(&volume(&[NORMAL]), 1, -1.0)), 0.0);
    }

    #[test]
    fn a_device_from_a_sink() {
        let mut sink = protocol::SinkInfo {
            index: 57,
            name: CString::new("alsa_output.pci.HiFi__HDMI1__sink").unwrap(),
            description: Some(CString::new("Raptor Lake-P/U/H cAVS HDMI / DisplayPort 1 Output").unwrap()),
            props: props(&[(Prop::DeviceBus, "pci"), (Prop::DeviceIconName, "video-display"), (Prop::DeviceProductName, "Raptor Lake-P/U/H cAVS")]),
            cvolume: volume(&[NORMAL, NORMAL]),
            ..Default::default()
        };
        sink.ports = vec![protocol::port_info::PortInfo {
            name: CString::new("[Out] HDMI1").unwrap(),
            description: Some(CString::new("HDMI / DisplayPort 1 Output").unwrap()),
            dir: protocol::port_info::PortDirection::Output,
            priority: 500,
            available: protocol::port_info::PortAvailable::Yes,
            port_type: protocol::port_info::PortType::Hdmi,
            availability_group: None,
        }];
        let d = output(&sink, "alsa_card.pci".into(), "alsa_output.pci.HiFi__Speaker__sink");
        assert_eq!((d.name.as_str(), d.origin.as_str(), d.kind, d.available, d.is_default), ("HDMI / DisplayPort 1 Output", "Raptor Lake-P/U/H cAVS", DeviceKind::Hdmi, true, false));
        // No monitor plugged in: not available
        sink.ports[0].available = protocol::port_info::PortAvailable::No;
        assert!(!output(&sink, String::new(), "").available);
        // No port: the description without its product
        sink.ports.clear();
        let d = output(&sink, String::new(), "alsa_output.pci.HiFi__HDMI1__sink");
        assert_eq!(d.name, "HDMI / DisplayPort 1 Output");
        assert!(d.available && d.is_default);
    }

    #[test]
    fn monitors_and_event_sounds_are_left_out() {
        let monitor = protocol::SourceInfo { monitor_of_sink_index: Some(57), ..Default::default() };
        assert!(input(&monitor, String::new(), "").is_none());
        let event = protocol::SinkInputInfo { props: props(&[(Prop::MediaRole, "event")]), ..Default::default() };
        assert!(stream(&event, String::new()).is_none());
        let firefox = protocol::SinkInputInfo {
            index: 9,
            name: CString::new("AudioStream").unwrap(),
            props: props(&[(Prop::ApplicationName, "Firefox"), (Prop::ApplicationProcessBinary, "firefox"), (Prop::MediaName, "Lofi radio")]),
            corked: true,
            ..Default::default()
        };
        let s = stream(&firefox, "speakers".into()).unwrap();
        assert_eq!((s.app_name.as_str(), s.binary.as_str(), s.title.as_str(), s.paused), ("Firefox", "firefox", "Lofi radio", true));
    }
}
