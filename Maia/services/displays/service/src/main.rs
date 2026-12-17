//! maia-displays-service: the displays service of a Maia session.
//!
//! Started by the session after the compositor; ends with the compositor connection, on SIGTERM or
//! Ctrl+C. One instance per compositor: the socket name contains $WAYLAND_DISPLAY.
//!
//! Socket: $MAIA_DISPLAYS_SOCKET, or $XDG_RUNTIME_DIR/maia/displays-$WAYLAND_DISPLAY.sock
//! Settings: $MAIA_DISPLAYS_SETTINGS, or $MAIA_CONFIG_DIR/maia-displays-service.json
//! Backend: $MAIA_DISPLAYS_BACKEND = "wlr" (default; wlr-output-management) or "fake" (a simulated
//! laptop with a monitor). A compositor without the protocol (KWin) leaves the service running with
//! nothing to configure: its screens are KDE's.

#![forbid(unsafe_code)]

use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::PathBuf;

use maia_displays::displays::Displays;
use maia_displays::rpc::{DisplaysService, Hub};
use maia_displays::store::{self, Store};
use maia_displays::{fake, wlr};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

fn socket_path() -> PathBuf {
    if let Some(path) = std::env::var_os("MAIA_DISPLAYS_SOCKET") {
        return PathBuf::from(path);
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    let display = display.rsplit('/').next().unwrap_or("wayland-0").to_string();
    runtime.join("maia").join(format!("displays-{display}.sock"))
}

/// Takes over the socket path, unless another service still answers there
fn bind(path: &PathBuf) -> std::io::Result<tokio::net::UnixListener> {
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    if std::os::unix::net::UnixStream::connect(path).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            format!("another maia-displays-service already serves {}", path.display()),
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
            eprintln!("maia-displays-service: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let backend = std::env::var("MAIA_DISPLAYS_BACKEND").unwrap_or_else(|_| wlr::NAME.into());
    if backend != wlr::NAME && backend != fake::NAME {
        return Err(format!("unknown backend \"{backend}\" ({} or {})", wlr::NAME, fake::NAME).into());
    }
    let path = socket_path();
    let listener = bind(&path)?;
    let socket_inode = std::fs::metadata(&path)?.ino();
    let store = store::default_path().map(|p| Store::open(&p)).unwrap_or_else(Store::in_memory);

    let local = tokio::task::LocalSet::new();
    let result = local
        .run_until(async {
            let (event_sender, events) = mpsc::unbounded_channel();
            let (command_sender, commands) = mpsc::unbounded_channel();

            // The backend: the compositor's protocol, or the fake machine; without the protocol
            // (KWin) nothing to configure
            let (info, backend_task): (_, std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>) = if backend == fake::NAME {
                (fake::info(), Box::pin(fake::run(event_sender, commands)))
            } else {
                match wlr::connect() {
                    Ok(session) => (wlr::info(), Box::pin(wlr::run(session, event_sender, commands))),
                    Err(error) => {
                        eprintln!("maia-displays-service: {error}; the screens are configured by the compositor's own tools");
                        drop(event_sender);
                        (maia_displays::backend::BackendInfo { name: "none".into(), can_configure: false }, Box::pin(std::future::pending()))
                    }
                }
            };
            let hub = Hub::new(Displays::new(&info.name, info.can_configure, store), command_sender);
            let service = DisplaysService::client(hub.clone());
            tokio::task::spawn_local(Hub::run(hub, events));

            eprintln!("maia-displays-service {} ({}) serves {}", env!("CARGO_PKG_VERSION"), info.name, path.display());
            let accept = async {
                loop {
                    match listener.accept().await {
                        Ok((stream, _)) => maia_displays::rpc::serve(stream, service.clone()),
                        Err(error) => eprintln!("maia-displays-service: accept: {error}"),
                    }
                }
            };
            let mut terminate = signal(SignalKind::terminate())?;
            let mut interrupt = signal(SignalKind::interrupt())?;
            tokio::select! {
                _ = accept => {}
                _ = backend_task => {}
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
