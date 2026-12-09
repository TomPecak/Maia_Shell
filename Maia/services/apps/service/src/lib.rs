//! Maia apps service (maia-apps-service).
//!
//! The applications of the session and what opens what, for the shells and Maia's apps: the
//! desktop entries (followed while the session runs), the defaults and associations of types
//! (mimeapps.list, with the types' parents from shared-mime-info), the user's favourite
//! applications (favorites.rs), the lists of pinned applications of the shells' taskbars, docks
//! and start menus (pins.rs), both in the service's own settings file (settings.rs), and starting applications with files or URLs and the activation
//! token of the click.
//!
//! ```text
//!   file manager, shell ──Cap'n Proto: AppService──► rpc.rs ──► index.rs    the applications, what opens a type
//!   (Maia.Apps)          ◄── the applications again ──┘  │      ├ desktop.rs  .desktop files
//!                                                         │      └ mimeapps.rs defaults, associations
//!                                                         └──► launch.rs   Exec= with files, the token
//!                                                               └ starter.rs ──► maia-session-service (startApp)
//! ```
//!
//! The service knows what to start; the session starts it (startApp of session.capnp), keeps the
//! list of running applications and ends them with the session. Without a session
//! ($MAIA_SESSION_SOCKET unset: tests, a program outside Maia) the service starts them itself.
//!
//! One thread for the event loop (tokio current_thread; Cap'n Proto objects are not Send); the
//! disk only on blocking threads.

// No unsafe code, but for setsid() in a started application (launch::spawn_here)
#![deny(unsafe_code)]

pub mod apps_capnp {
    include!(concat!(env!("OUT_DIR"), "/apps_capnp.rs"));
}

/// The session service's contract: it starts the applications (starter.rs)
#[allow(clippy::match_single_binding)]
pub mod session_capnp {
    include!(concat!(env!("OUT_DIR"), "/session_capnp.rs"));
}

pub mod desktop;
pub mod favorites;
pub mod pins;
pub mod settings;
pub mod index;
pub mod launch;
pub mod mimeapps;
pub mod rpc;
pub mod starter;
pub mod terminals;
