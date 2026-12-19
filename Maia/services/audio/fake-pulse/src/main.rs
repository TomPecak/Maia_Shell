//! maia-fake-pulse-server <socket>: a fake PulseAudio server (a laptop with a monitor, no sound) for
//! the tests of Maia.Audio and Maia Settings; ends on SIGTERM or Ctrl+C. Clients find it through
//! PULSE_SERVER=unix:<socket>.

#![forbid(unsafe_code)]

use maia_fake_pulse::{FakeServer, World};
use tokio::signal::unix::{SignalKind, signal};

fn main() -> std::process::ExitCode {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("usage: maia-fake-pulse-server <socket>");
        return std::process::ExitCode::FAILURE;
    };
    let path = std::path::PathBuf::from(path);
    let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("maia-fake-pulse-server: {error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let local = tokio::task::LocalSet::new();
    let result = local.block_on(&runtime, async {
        let _server = FakeServer::start(&path, World::laptop())?;
        eprintln!("maia-fake-pulse-server serves {}", path.display());
        let mut terminate = signal(SignalKind::terminate())?;
        let mut interrupt = signal(SignalKind::interrupt())?;
        tokio::select! {
            _ = terminate.recv() => {}
            _ = interrupt.recv() => {}
        }
        Ok::<(), std::io::Error>(())
    });
    let _ = std::fs::remove_file(&path);
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("maia-fake-pulse-server: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
