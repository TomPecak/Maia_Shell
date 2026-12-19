//! Maia audio service (maia-audio-service).
//!
//! The process of a Maia session that knows the sound: the outputs and inputs, the default ones,
//! their volumes, the applications that play and the cards' profiles. It serves the shells, Maia
//! Settings and desktop widgets over Cap'n Proto (../contract/audio.capnp) through the Maia.Audio
//! QML module.
//!
//! ```text
//!   pipewire-pulse /       pulse.rs           audio.rs + model.rs         rpc.rs            clients
//!   PulseAudio      ◄────► our connection ──► what is known, as      ──► whole state ───► Maia.Audio
//!   (fake.rs: tests)       (the protocol's    clients see it               volumes, defaults ◄──
//!                           encoding: crate)
//! ```
//!
//! The sound server remembers the volumes and the default devices (WirePlumber); the service never
//! changes the default device by itself (a device plugged in does not take the sound away). Maia's
//! own setting (over-amplification) is in store.rs.
//!
//! One thread (tokio current_thread): Cap'n Proto objects are not Send and the work is tiny.
//! Nothing blocks: the sound server and the clients are awaited, never waited for. No unsafe code.

#![forbid(unsafe_code)]

pub mod audio_capnp {
    include!(concat!(env!("OUT_DIR"), "/audio_capnp.rs"));
}

pub mod audio;
pub mod fake;
pub mod model;
pub mod pulse;
pub mod rpc;
pub mod store;
