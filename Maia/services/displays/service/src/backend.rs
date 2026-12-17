//! What a backend (the compositor's protocol, or the fake one) and the rest of the service exchange.
//!
//! A backend runs as one task: it reports the screens whole after every change the compositor
//! finishes (wlr-output-management's `done`), and applies the layouts it is given. Both directions
//! are channels, so the RPC side never waits for the compositor.

use tokio::sync::oneshot;

use crate::layout::Layout;
use crate::model::Output;

#[derive(Debug)]
pub enum BackendEvent {
    /// The screens as they are now, all of them
    Outputs(Vec<Output>),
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
    Apply { layout: Layout, test_only: bool, reply: oneshot::Sender<Applied> },
}

/// What the backend is and can do
#[derive(Clone, Debug)]
pub struct BackendInfo {
    pub name: String,
    pub can_configure: bool,
}
