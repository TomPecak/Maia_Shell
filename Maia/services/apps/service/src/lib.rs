//! Maia apps service (maia-apps-service).
//!
//! The applications of the session and what opens what, for the shells and Maia's apps: the
//! desktop entries (followed while the session runs), the defaults and associations of types
//! (mimeapps.list, with the types' parents from shared-mime-info), and starting applications with
//! files or URLs and the activation token of the click.
//!
//! ```text
//!   file manager, shell ──Cap'n Proto: AppService──► rpc.rs ──► index.rs    the applications, what opens a type
//!   (Maia.Apps)          ◄── the applications again ──┘  │      ├ desktop.rs  .desktop files
//!                                                         │      └ mimeapps.rs defaults, associations
//!                                                         └──► launch.rs   Exec= with files, the token
//! ```
//!
//! One thread for the event loop (tokio current_thread; Cap'n Proto objects are not Send); the
//! disk only on blocking threads.

#![forbid(unsafe_code)]

pub mod apps_capnp {
    include!(concat!(env!("OUT_DIR"), "/apps_capnp.rs"));
}

pub mod desktop;
pub mod index;
pub mod launch;
pub mod mimeapps;
pub mod rpc;
