//! Layouts: how the screens of a set are arranged, the default one for a set seen for the first
//! time, and the checks before one goes to the compositor.
//!
//! The default: the primary screen is an external monitor (the largest one), else the built-in
//! panel; every screen in its preferred mode; the scale from the screen's density (about 110 logical
//! dpi for a monitor, 135 for a built-in panel, which is seen from closer), rounded down to a
//! quarter, never under 1; the primary screen at 0,0 and the others to its right, top aligned. The
//! screen at 0,0 is where a window lands that names no screen: the shell's too.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{Output, Transform};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutputConfig {
    pub enabled: bool,
    pub width: u32,
    pub height: u32,
    /// mHz, 0: any refresh rate of this size
    pub refresh: u32,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    #[serde(default)]
    pub transform: Transform,
}

impl OutputConfig {
    /// Its size on the desktop (logical pixels)
    pub fn logical_size(&self) -> (i32, i32) {
        let (w, h) = (f64::from(self.width) / self.scale, f64::from(self.height) / self.scale);
        let (w, h) = (w.round() as i32, h.round() as i32);
        if self.transform.sideways() { (h, w) } else { (w, h) }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub primary: String,
    pub outputs: BTreeMap<String, OutputConfig>,
}

/// Logical dpi the default scale aims at, by how far the eyes are: a monitor at arm's length, a
/// laptop's panel closer, a TV across the room (as KWin tells a TV: a screen over 50 cm tall)
const MONITOR_DPI: f64 = 110.0;
const PANEL_DPI: f64 = 135.0;
const TV_DPI: f64 = 35.0;
const TV_HEIGHT_MM: u32 = 500;
/// Logical pixels left at least, each way
const MIN_LOGICAL: f64 = 800.0;
/// Below this the scale is 1: a slight scaling only blurs
const LOWEST_SCALE: f64 = 1.2;

fn quarter(value: f64) -> f64 {
    (value * 4.0).round() / 4.0
}

/// The default scale of a screen in a mode: its density over the target of its kind, to the nearest
/// quarter (what Maia Settings offers); 1 below 1.2, with a size under 3 mm (a screen misreporting
/// it) or none, and never so large that fewer than 800 logical pixels are left either way
pub fn default_scale(output: &Output, width_px: u32, height_px: u32) -> f64 {
    if output.physical_width < 3 || output.physical_height < 3 || width_px == 0 || height_px == 0 {
        return 1.0;
    }
    let target = if output.built_in {
        PANEL_DPI
    } else if output.physical_height > TV_HEIGHT_MM {
        TV_DPI
    } else {
        MONITOR_DPI
    };
    let dpi_x = f64::from(width_px) / (f64::from(output.physical_width) / 25.4);
    let dpi_y = f64::from(height_px) / (f64::from(output.physical_height) / 25.4);
    let scale = dpi_x.min(dpi_y) / target;
    if scale < LOWEST_SCALE {
        return 1.0;
    }
    // The largest quarter that leaves 800 logical pixels
    let largest = ((f64::from(width_px.min(height_px)) / MIN_LOGICAL) * 4.0 + 1e-6).floor() / 4.0;
    quarter(scale).min(largest).clamp(1.0, 3.0)
}

/// The screen that is primary by default: the largest external one, else the largest
pub fn default_primary(outputs: &[Output]) -> Option<&Output> {
    let area = |o: &Output| {
        let physical = u64::from(o.physical_width) * u64::from(o.physical_height);
        let pixels = o.preferred_mode().map(|m| u64::from(m.width) * u64::from(m.height)).unwrap_or(0);
        (physical, pixels)
    };
    outputs.iter().max_by(|a, b| {
        (!a.built_in, area(a)).cmp(&(!b.built_in, area(b))).then_with(|| b.name.cmp(&a.name))
    })
}

/// The layout of a set seen for the first time
pub fn default_layout(outputs: &[Output]) -> Layout {
    let Some(primary) = default_primary(outputs) else { return Layout::default() };
    // The primary first, the others by connector
    let mut order: Vec<&Output> = outputs.iter().collect();
    order.sort_by(|a, b| (a.id != primary.id).cmp(&(b.id != primary.id)).then_with(|| a.name.cmp(&b.name)));

    let mut layout = Layout { primary: primary.id.clone(), outputs: BTreeMap::new() };
    let mut x = 0;
    for output in order {
        let Some(mode) = output.preferred_mode() else { continue };
        let config = OutputConfig {
            enabled: true,
            width: mode.width,
            height: mode.height,
            refresh: mode.refresh,
            x,
            y: 0,
            scale: default_scale(output, mode.width, mode.height),
            transform: Transform::Normal,
        };
        x += config.logical_size().0;
        layout.outputs.insert(output.id.clone(), config);
    }
    layout
}

/// The layout the screens have now (what the compositor reports), with a primary screen
pub fn current_layout(outputs: &[Output], primary: &str) -> Layout {
    let mut layout = Layout { primary: primary.to_string(), outputs: BTreeMap::new() };
    for output in outputs {
        let mode = output.current_mode.and_then(|i| output.modes.get(i)).or_else(|| output.preferred_mode());
        let (width, height, refresh) = mode.map(|m| (m.width, m.height, m.refresh)).unwrap_or((0, 0, 0));
        layout.outputs.insert(
            output.id.clone(),
            OutputConfig {
                enabled: output.enabled,
                width,
                height,
                refresh,
                x: output.x,
                y: output.y,
                scale: output.scale,
                transform: output.transform,
            },
        );
    }
    layout
}

/// Whether the compositor can be given this layout for these screens
pub fn validate(layout: &Layout, outputs: &[Output]) -> Result<(), String> {
    if layout.outputs.len() != outputs.len() || outputs.iter().any(|o| !layout.outputs.contains_key(&o.id)) {
        return Err("the layout is not for the screens connected now".into());
    }
    if !layout.outputs.values().any(|c| c.enabled) {
        return Err("at least one screen has to stay on".into());
    }
    match layout.outputs.get(&layout.primary) {
        Some(c) if c.enabled => {}
        Some(_) => return Err("the primary screen has to be on".into()),
        None => return Err(format!("no screen “{}”", layout.primary)),
    }
    for output in outputs {
        let config = &layout.outputs[&output.id];
        if !config.enabled {
            continue;
        }
        if output.find_mode(config.width, config.height, config.refresh).is_none() {
            return Err(format!("{} has no mode {}x{}", output.name, config.width, config.height));
        }
        if !(config.scale >= 0.5 && config.scale <= 4.0) {
            return Err(format!("the scale {} of {} is out of 0.5–4", config.scale, output.name));
        }
    }
    Ok(())
}

/// Moves the screens so that the top left of all of them is 0,0
pub fn normalized(mut layout: Layout) -> Layout {
    let enabled = || layout.outputs.values().filter(|c| c.enabled);
    let (Some(min_x), Some(min_y)) = (enabled().map(|c| c.x).min(), enabled().map(|c| c.y).min()) else { return layout };
    for config in layout.outputs.values_mut() {
        config.x -= min_x;
        config.y -= min_y;
    }
    layout
}

/// A layout remembered for a set, fitted to the screens as they are now: the same screens, a
/// primary screen that is on
pub fn fitted(mut layout: Layout, outputs: &[Output]) -> Option<Layout> {
    if validate(&layout, outputs).is_err() {
        // The primary screen off (or gone from the layout): the first one that is on
        if let Some(first_on) = layout.outputs.iter().find(|(_, c)| c.enabled).map(|(id, _)| id.clone()) {
            if !layout.outputs.get(&layout.primary).is_some_and(|c| c.enabled) {
                layout.primary = first_on;
            }
        }
    }
    validate(&layout, outputs).ok().map(|()| layout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mode;

    fn mode(width: u32, height: u32, preferred: bool) -> Mode {
        Mode { width, height, refresh: 60000, preferred }
    }

    /// The user's machine: a 15.6" laptop panel and a 27" 4K Dell
    fn laptop() -> Output {
        let mut o = Output::new("eDP-1", "BOE", "0x0A7C", "");
        o.physical_width = 310;
        o.physical_height = 170;
        o.modes = vec![mode(1920, 1080, true)];
        o
    }
    fn dell() -> Output {
        let mut o = Output::new("DP-1", "Dell Inc.", "DELL U2725QE", "29JM934");
        o.physical_width = 600;
        o.physical_height = 340;
        o.modes = vec![mode(3840, 2160, true), mode(1920, 1080, false)];
        o
    }

    fn screen(connector: &str, width_mm: u32, height_mm: u32) -> Output {
        let mut o = Output::new(connector, "X", "Y", connector);
        (o.physical_width, o.physical_height) = (width_mm, height_mm);
        o
    }

    #[test]
    fn scales_follow_the_density() {
        // What the user chose: a 27" 4K monitor (163 dpi) at 1.5, a 14" full HD panel (158 dpi) at 1
        assert_eq!(default_scale(&screen("DP-1", 597, 336), 3840, 2160), 1.5);
        assert_eq!(default_scale(&screen("eDP-1", 309, 174), 1920, 1080), 1.0);
        assert_eq!(default_scale(&dell(), 3840, 2160), 1.5);
        assert_eq!(default_scale(&laptop(), 1920, 1080), 1.0);
        // Monitors: 24" 4K 1.75, 32" 4K 1.25, 27" 1440p and 24" full HD 1, a 34" ultrawide 1
        assert_eq!(default_scale(&screen("DP-2", 527, 296), 3840, 2160), 1.75);
        assert_eq!(default_scale(&screen("DP-2", 698, 393), 3840, 2160), 1.25);
        assert_eq!(default_scale(&screen("DP-2", 597, 336), 2560, 1440), 1.0);
        assert_eq!(default_scale(&screen("DP-2", 530, 300), 1920, 1080), 1.0);
        assert_eq!(default_scale(&screen("DP-2", 800, 335), 3440, 1440), 1.0);
        // Panels: 13.3" 2560x1600 1.75, 13" 3K 2, 15.6" 4K 2; 13.3" full HD 1.25 (1.23: just over
        // 1.2, and 800 logical pixels high leave room for 1.25)
        assert_eq!(default_scale(&screen("eDP-1", 286, 179), 2560, 1600), 1.75);
        assert_eq!(default_scale(&screen("eDP-1", 290, 193), 3000, 2000), 2.0);
        assert_eq!(default_scale(&screen("eDP-1", 344, 194), 3840, 2160), 2.0);
        assert_eq!(default_scale(&screen("eDP-1", 294, 165), 1920, 1080), 1.25);
        // TVs (over 50 cm tall): 55" 4K 2.25, 65" full HD 1
        assert_eq!(default_scale(&screen("HDMI-A-1", 1210, 680), 3840, 2160), 2.25);
        assert_eq!(default_scale(&screen("HDMI-A-1", 1430, 800), 1920, 1080), 1.0);
        // Never under 800 logical pixels: a dense 1366x768 panel stays at 1
        assert_eq!(default_scale(&screen("eDP-1", 200, 112), 1366, 768), 1.0);
        // No size, or a misreported one (under 3 mm): 1
        assert_eq!(default_scale(&Output::new("HEADLESS-1", "", "", ""), 1920, 1080), 1.0);
        assert_eq!(default_scale(&screen("DP-3", 2, 1), 3840, 2160), 1.0);
    }

    #[test]
    fn the_monitor_is_primary_and_at_the_origin() {
        let layout = default_layout(&[laptop(), dell()]);
        assert_eq!(layout.primary, dell().id);
        let d = &layout.outputs[&dell().id];
        let l = &layout.outputs[&laptop().id];
        assert_eq!((d.x, d.y, d.scale, d.width), (0, 0, 1.5, 3840));
        // The laptop to its right: 3840 / 1.5
        assert_eq!((l.x, l.y, l.scale), (2560, 0, 1.0));
        assert!(validate(&layout, &[laptop(), dell()]).is_ok());
    }

    #[test]
    fn a_laptop_alone() {
        let layout = default_layout(&[laptop()]);
        assert_eq!(layout.primary, laptop().id);
        assert_eq!(layout.outputs[&laptop().id].x, 0);
        assert!(default_layout(&[]).outputs.is_empty());
    }

    #[test]
    fn two_monitors_the_larger_is_primary() {
        let mut small = Output::new("DP-2", "A", "Small", "1");
        small.physical_width = 520;
        small.physical_height = 290;
        small.modes = vec![mode(1920, 1080, true)];
        assert_eq!(default_layout(&[small, dell()]).primary, dell().id);
    }

    #[test]
    fn checks() {
        let screens = [laptop(), dell()];
        let good = default_layout(&screens);
        let mut off = good.clone();
        off.outputs.values_mut().for_each(|c| c.enabled = false);
        assert!(validate(&off, &screens).is_err());
        let mut primary_off = good.clone();
        primary_off.outputs.get_mut(&dell().id).unwrap().enabled = false;
        assert!(validate(&primary_off, &screens).is_err());
        let mut no_mode = good.clone();
        no_mode.outputs.get_mut(&dell().id).unwrap().width = 1234;
        assert!(validate(&no_mode, &screens).is_err());
        let mut bad_scale = good.clone();
        bad_scale.outputs.get_mut(&laptop().id).unwrap().scale = 0.0;
        assert!(validate(&bad_scale, &screens).is_err());
        assert!(validate(&good, &[laptop()]).is_err());
    }

    #[test]
    fn a_remembered_layout_fits_a_primary_that_is_off() {
        let screens = [laptop(), dell()];
        let mut layout = default_layout(&screens);
        layout.outputs.get_mut(&dell().id).unwrap().enabled = false;
        let fitted = fitted(layout, &screens).unwrap();
        assert_eq!(fitted.primary, laptop().id);
    }

    #[test]
    fn normalizing_moves_to_the_origin() {
        let mut layout = default_layout(&[laptop(), dell()]);
        layout.outputs.values_mut().for_each(|c| {
            c.x -= 500;
            c.y += 40;
        });
        let n = normalized(layout);
        assert_eq!(n.outputs[&dell().id].x, 0);
        assert_eq!(n.outputs[&dell().id].y, 0);
        assert_eq!(n.outputs[&laptop().id].x, 2560);
    }

    #[test]
    fn rotated_screens_swap_width_and_height() {
        let config = OutputConfig { enabled: true, width: 3840, height: 2160, refresh: 0, x: 0, y: 0, scale: 2.0, transform: Transform::Rotate90 };
        assert_eq!(config.logical_size(), (1080, 1920));
    }

    #[test]
    fn the_current_layout_reads_the_screens() {
        let mut d = dell();
        d.current_mode = Some(0);
        d.x = 10;
        d.scale = 1.5;
        let layout = current_layout(&[d.clone()], &d.id);
        assert_eq!(layout.outputs[&d.id].x, 10);
        assert_eq!(layout.outputs[&d.id].scale, 1.5);
        assert_eq!(layout.outputs[&d.id].width, 3840);
    }
}
