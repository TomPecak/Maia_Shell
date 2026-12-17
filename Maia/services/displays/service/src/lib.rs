//! Maia displays service (maia-displays-service).
//!
//! The process of a Maia session that knows the screens: which are connected, how they are
//! arranged, which one is primary; one abstraction over the compositors' own protocols. Under a
//! wlroots compositor it remembers a layout per set of screens and applies it when the set comes
//! back (a new set gets a default layout); KWin remembers them itself and is left to. It serves the
//! shells and Maia Settings over Cap'n Proto (../contract/displays.capnp) through the
//! Maia.Displays QML module.
//!
//! ```text
//!   wlroots (wlr.rs)                         displays.rs (the decisions)           clients
//!   KWin (kde.rs)      ──► screens ────────► set → remembered / default ─────────► whole state
//!   fake.rs            ◄── Command::Apply ◄── apply, setPrimary (rpc.rs) ◄───────── Maia.Displays
//! ```
//!
//! - `model`: the screens and their ids; `layout`: the default layout, the checks; `store`: the
//!   remembered layouts (maia-displays-service.json, not under KWin).
//! - `wlr`: wlroots compositors (Wayfire, Sway); `kde`: KWin; `wayland`: their shared connection;
//!   `fake`: a simulated laptop with a monitor, as either kind.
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
pub mod kde;
pub mod kde_protocols;
pub mod store;
pub mod wayland;
pub mod wlr;
