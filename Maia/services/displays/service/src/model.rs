//! The screens as plain values, and what identifies them.
//!
//! A screen's `id` is its make, model and serial number (from EDID); the connector name joins it
//! when the serial is missing, so a monitor keeps its id on every connector, and two identical
//! monitors without serials are still told apart. A *set* is the sorted ids of the screens connected
//! together: the key of a remembered layout.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Transform {
    #[default]
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl Transform {
    /// wl_output.transform's value (the same order as the contract's enum)
    pub fn from_wayland(value: u32) -> Transform {
        use Transform::*;
        [Normal, Rotate90, Rotate180, Rotate270, Flipped, Flipped90, Flipped180, Flipped270]
            .get(value as usize)
            .copied()
            .unwrap_or(Normal)
    }

    pub fn to_wayland(self) -> u32 {
        self as u32
    }

    /// Turned by a quarter: width and height swap places
    pub fn sideways(self) -> bool {
        matches!(self, Transform::Rotate90 | Transform::Rotate270 | Transform::Flipped90 | Transform::Flipped270)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    /// mHz, 0 unknown
    pub refresh: u32,
    pub preferred: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub description: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    pub built_in: bool,
    /// Millimetres, 0 unknown
    pub physical_width: u32,
    pub physical_height: u32,
    pub modes: Vec<Mode>,
    pub enabled: bool,
    pub current_mode: Option<usize>,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: Transform,
}

impl Output {
    /// A screen with its id made from what it reports
    #[allow(clippy::too_many_arguments)]
    pub fn new(name: &str, make: &str, model: &str, serial: &str) -> Output {
        Output {
            id: identity(make, model, serial, name),
            name: name.to_string(),
            description: String::new(),
            make: make.to_string(),
            model: model.to_string(),
            serial: serial.to_string(),
            built_in: is_built_in(name),
            physical_width: 0,
            physical_height: 0,
            modes: Vec::new(),
            enabled: true,
            current_mode: None,
            x: 0,
            y: 0,
            scale: 1.0,
            transform: Transform::Normal,
        }
    }

    /// The mode it would like: the preferred one, else the largest
    pub fn preferred_mode(&self) -> Option<&Mode> {
        self.modes.iter().find(|m| m.preferred).or_else(|| {
            self.modes.iter().max_by_key(|m| (u64::from(m.width) * u64::from(m.height), m.refresh))
        })
    }

    pub fn find_mode(&self, width: u32, height: u32, refresh: u32) -> Option<usize> {
        self.modes.iter().position(|m| m.width == width && m.height == height && (refresh == 0 || m.refresh == refresh))
    }
}

/// A laptop's or a tablet's own panel
pub fn is_built_in(name: &str) -> bool {
    name.starts_with("eDP") || name.starts_with("LVDS") || name.starts_with("DSI")
}

/// The id of a screen: make, model, serial; the connector when the serial is missing
pub fn identity(make: &str, model: &str, serial: &str, name: &str) -> String {
    let mut parts: Vec<&str> = [make, model, serial].into_iter().map(str::trim).filter(|p| !p.is_empty()).collect();
    if serial.trim().is_empty() {
        parts.push(name);
    }
    parts.join(" ")
}

/// The set of the screens connected together: their ids, sorted
pub fn set_of(outputs: &[Output]) -> Vec<String> {
    let mut ids: Vec<String> = outputs.iter().map(|o| o.id.clone()).collect();
    ids.sort();
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert_eq!(identity("Dell Inc.", "DELL U2725QE", "29JM934", "DP-1"), "Dell Inc. DELL U2725QE 29JM934");
        // The same monitor on another connector: the same id
        assert_eq!(identity("Dell Inc.", "DELL U2725QE", "29JM934", "HDMI-A-1"), "Dell Inc. DELL U2725QE 29JM934");
        // No serial (a laptop's panel): the connector joins
        assert_eq!(identity("BOE", "0x0A7C", "", "eDP-1"), "BOE 0x0A7C eDP-1");
        // Nothing reported (a headless or virtual output): the connector alone
        assert_eq!(identity("", "", "", "HEADLESS-1"), "HEADLESS-1");
    }

    #[test]
    fn built_in_panels() {
        assert!(is_built_in("eDP-1") && is_built_in("LVDS-1") && is_built_in("DSI-1"));
        assert!(!is_built_in("DP-1") && !is_built_in("HDMI-A-1") && !is_built_in("HEADLESS-1"));
    }

    #[test]
    fn sets_are_sorted() {
        let a = Output::new("DP-1", "Dell", "U27", "1");
        let b = Output::new("eDP-1", "BOE", "X", "");
        assert_eq!(set_of(&[a.clone(), b.clone()]), set_of(&[b, a]));
    }

    #[test]
    fn transforms() {
        assert_eq!(Transform::from_wayland(1), Transform::Rotate90);
        assert_eq!(Transform::from_wayland(99), Transform::Normal);
        assert!(Transform::Rotate270.sideways() && !Transform::Rotate180.sideways());
    }
}
