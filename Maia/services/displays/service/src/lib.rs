//! Maia displays service (maia-displays-service).
//!
//! The process of a Maia session that knows the screens: which are connected, how they are
//! arranged, which one is primary. It remembers a layout per set of screens and applies it when the
//! set comes back; a new set gets a default layout. It serves the shells and Maia Settings over
//! Cap'n Proto (../contract/displays.capnp) through the Maia.Displays QML module.
//!
//! ```text
//!   compositor (wlr-output-      backend: wlr.rs      displays.rs (the decisions)     clients
//!   management) or fake.rs ────► screens ──────────► set → remembered / default ───► whole state
//!                          ◄──── Command::Apply ◄───── apply, setPrimary (rpc.rs) ◄── Maia.Displays
//! ```
//!
//! - `model`: the screens and their ids; `layout`: the default layout, the checks; `store`: the
//!   remembered layouts (maia-displays-service.json).
//! - `wlr`: wlroots compositors (Wayfire); `fake`: a simulated laptop with a monitor.
//!
//! One thread (tokio current_thread): Cap'n Proto objects are not Send and the work is tiny.
//! Nothing blocks: the compositor and the clients are awaited, never waited for. No unsafe code.

#![forbid(unsafe_code)]

pub mod displays_capnp {
    include!(concat!(env!("OUT_DIR"), "/displays_capnp.rs"));
}

pub mod backend;
pub mod displays;
pub mod fake;
pub mod layout;
pub mod model;
pub mod rpc;
pub mod store;
pub mod wlr;
