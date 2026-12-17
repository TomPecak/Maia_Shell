//! A simulated machine for tests and interface work: no compositor, the screens of
//! $MAIA_DISPLAYS_FAKE ("laptop", "monitor", "laptop+monitor"; the default), every layout taken as
//! it is. MAIA_DISPLAYS_BACKEND=fake plays a wlroots compositor; fake-kde plays KWin: it remembers
//! the layouts itself and keeps the primary screen (the first in its order).

use tokio::sync::mpsc;

use crate::backend::{Applied, BackendEvent, BackendInfo, Command};
use crate::model::{Mode, Output};

pub const NAME: &str = "fake";
pub const NAME_KDE: &str = "fake-kde";

/// `remembers`: as KWin
pub fn info(remembers: bool) -> BackendInfo {
    BackendInfo { name: if remembers { NAME_KDE } else { NAME }.into(), can_configure: true, compositor_remembers: remembers }
}

fn mode(width: u32, height: u32, refresh: u32, preferred: bool) -> Mode {
    Mode { width, height, refresh, preferred }
}

/// A 15.6" full HD laptop panel
pub fn laptop() -> Output {
    let mut o = Output::new("eDP-1", "BOE", "0x0A7C", "");
    o.description = "BOE 0x0A7C (eDP-1)".into();
    (o.physical_width, o.physical_height) = (310, 170);
    o.modes = vec![mode(1920, 1080, 60000, true), mode(1280, 720, 60000, false)];
    o.current_mode = Some(0);
    o
}

/// A 27" 4K monitor
pub fn monitor() -> Output {
    let mut o = Output::new("DP-1", "Dell Inc.", "DELL U2725QE", "29JM934");
    o.description = "Dell Inc. DELL U2725QE 29JM934 (DP-1)".into();
    (o.physical_width, o.physical_height) = (600, 340);
    o.modes = vec![mode(3840, 2160, 59997, true), mode(2560, 1440, 59951, false), mode(1920, 1080, 60000, false)];
    o.current_mode = Some(0);
    o.x = 1920;
    o
}

pub fn outputs_from(spec: &str) -> Vec<Output> {
    spec.split('+')
        .filter_map(|name| match name.trim() {
            "laptop" => Some(laptop()),
            "monitor" => Some(monitor()),
            _ => None,
        })
        .collect()
}

pub async fn run(remembers: bool, events: mpsc::UnboundedSender<BackendEvent>, mut commands: mpsc::UnboundedReceiver<Command>) {
    let spec = std::env::var("MAIA_DISPLAYS_FAKE").unwrap_or_else(|_| "laptop+monitor".into());
    let mut outputs = outputs_from(&spec);
    // As KWin: the built-in screen first in its order until told otherwise
    let mut primary = remembers.then(|| outputs.iter().find(|o| o.built_in).or(outputs.first()).map(|o| o.id.clone())).flatten();
    if events.send(BackendEvent::Outputs { outputs: outputs.clone(), primary: primary.clone() }).is_err() {
        return;
    }
    while let Some(command) = commands.recv().await {
        match command {
            Command::Apply { layout, test_only, reply } => {
                if !test_only {
                    for output in &mut outputs {
                        if let Some(c) = layout.outputs.get(&output.id) {
                            output.enabled = c.enabled;
                            output.current_mode = c.enabled.then(|| output.find_mode(c.width, c.height, c.refresh)).flatten();
                            output.x = c.x;
                            output.y = c.y;
                            output.scale = c.scale;
                            output.transform = c.transform;
                        }
                    }
                    if remembers {
                        primary = Some(layout.primary.clone());
                    }
                }
                let _ = reply.send(Applied::Done);
                if !test_only && events.send(BackendEvent::Outputs { outputs: outputs.clone(), primary: primary.clone() }).is_err() {
                    return;
                }
            }
        }
    }
}
