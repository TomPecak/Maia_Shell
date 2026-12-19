//! maia-audio-service: the audio service of a Maia session.
//!
//! Started by the session; ends on SIGTERM or Ctrl+C. One instance per user session (the sound
//! server is the user's, not a compositor's).
//!
//! Socket: $MAIA_AUDIO_SOCKET, or $XDG_RUNTIME_DIR/maia/audio.sock
//! Settings: $MAIA_AUDIO_SETTINGS, or $MAIA_CONFIG_DIR/maia-audio-service.json
//! Sound server: $PULSE_SERVER (unix:…), or $XDG_RUNTIME_DIR/pulse/native (pipewire-pulse);
//! $MAIA_AUDIO_BACKEND=fake: a fake one of its own (a laptop with a monitor, no sound at all).

#![forbid(unsafe_code)]

use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::PathBuf;

use maia_audio::rpc::{AudioService, Hub};
use maia_audio::store::{self, Store};
use maia_audio::{fake, pulse};
use tokio::signal::unix::{SignalKind, signal};

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

fn socket_path() -> PathBuf {
    std::env::var_os("MAIA_AUDIO_SOCKET").map(PathBuf::from).unwrap_or_else(|| runtime_dir().join("maia").join("audio.sock"))
}

/// Takes over the socket path, unless another service still answers there
fn bind(path: &PathBuf) -> std::io::Result<tokio::net::UnixListener> {
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    if std::os::unix::net::UnixStream::connect(path).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            format!("another maia-audio-service already serves {}", path.display()),
        ));
    }
    let _ = std::fs::remove_file(path);
    tokio::net::UnixListener::bind(path)
}

fn main() -> std::process::ExitCode {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    match runtime.map_err(Into::into).and_then(|runtime| runtime.block_on(run())) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("maia-audio-service: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let backend = std::env::var("MAIA_AUDIO_BACKEND").unwrap_or_default();
    if !backend.is_empty() && backend != fake::NAME {
        return Err(format!("unknown backend \"{backend}\" (none, or {})", fake::NAME).into());
    }
    let path = socket_path();
    let listener = bind(&path)?;
    let socket_inode = std::fs::metadata(&path)?.ino();
    let store = store::default_path().map(|p| Store::open(&p)).unwrap_or_else(Store::in_memory);

    let local = tokio::task::LocalSet::new();
    let result = local
        .run_until(async {
            let server = if backend == fake::NAME {
                fake::start_for_service(path.parent().unwrap_or(&runtime_dir()))?
            } else {
                pulse::socket_path().ok_or("no XDG_RUNTIME_DIR: the sound server cannot be found")?
            };
            let hub = Hub::new(store);
            let service = AudioService::client(hub.clone());
            tokio::task::spawn_local(Hub::run(hub, server));

            eprintln!("maia-audio-service {} serves {}", env!("CARGO_PKG_VERSION"), path.display());
            let accept = async {
                loop {
                    match listener.accept().await {
                        Ok((stream, _)) => maia_audio::rpc::serve(stream, service.clone()),
                        Err(error) => eprintln!("maia-audio-service: accept: {error}"),
                    }
                }
            };
            let mut terminate = signal(SignalKind::terminate())?;
            let mut interrupt = signal(SignalKind::interrupt())?;
            tokio::select! {
                _ = accept => {}
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
            Ok::<(), Box<dyn std::error::Error>>(())
        })
        .await;

    if std::fs::metadata(&path).map(|m| m.ino() == socket_inode).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    result
}
