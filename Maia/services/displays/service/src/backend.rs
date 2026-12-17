//! What a backend (the compositor's protocol, or the fake one) and the rest of the service exchange.
//!
//! A backend runs as one task: it reports the screens whole after every change the compositor
//! finishes, and applies the layouts it is given. Both directions are channels, so the RPC side
//! never waits for the compositor.
//!
//! Two kinds of compositors:
//! - wlroots ones (wlr.rs) only show and change the screens: the service remembers a layout per set
//!   of screens and decides the primary one;
//! - KWin (kde.rs) remembers the layouts itself (kwinoutputconfig.json) and keeps the order of the
//!   screens, the first being the primary one: the service only shows and changes them.

use tokio::sync::oneshot;

use crate::layout::Layout;
use crate::model::Output;

#[derive(Debug)]
pub enum BackendEvent {
    /// The screens as they are now, all of them; `primary` the id of the compositor's primary
    /// screen when it has one (KWin's order), else None
    Outputs { outputs: Vec<Output>, primary: Option<String> },
}

#[derive(Debug, PartialEq)]
pub enum Applied {
    Done,
    /// The compositor refused it (its words, for logs)
    Failed(String),
    /// The screens changed meanwhile
    Cancelled,
    /// The backend is gone
    Unavailable,
}

#[derive(Debug)]
pub enum Command {
    /// The whole layout, its primary screen included (KWin: the first in its order)
    Apply { layout: Layout, test_only: bool, reply: oneshot::Sender<Applied> },
}

/// What the backend is and can do
#[derive(Clone, Debug)]
pub struct BackendInfo {
    pub name: String,
    pub can_configure: bool,
    /// The compositor remembers the layouts per set of screens and the primary screen itself
    /// (KWin): the service neither stores nor imposes any
    pub compositor_remembers: bool,
}

impl BackendInfo {
    /// A compositor whose screens are configured elsewhere
    pub fn none() -> BackendInfo {
        BackendInfo { name: "none".into(), can_configure: false, compositor_remembers: false }
    }
}
