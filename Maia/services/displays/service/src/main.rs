//! maia-displays-service: the displays service of a Maia session.
//!
//! Started by the session after the compositor; ends with the compositor connection, on SIGTERM or
//! Ctrl+C. One instance per compositor: the socket name contains $WAYLAND_DISPLAY.
//!
//! Socket: $MAIA_DISPLAYS_SOCKET, or $XDG_RUNTIME_DIR/maia/displays-$WAYLAND_DISPLAY.sock
//! Settings: $MAIA_DISPLAYS_SETTINGS, or $MAIA_CONFIG_DIR/maia-displays-service.json
//! Backend: $MAIA_DISPLAYS_BACKEND = "auto" (default: KWin's protocols, else wlroots'), "kde",
//! "wlr", "fake" (a simulated laptop with a monitor, as a wlroots compositor) or "fake-kde" (the
//! same as KWin). A compositor with neither protocol leaves the service running with nothing to
//! configure.

#![forbid(unsafe_code)]

use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::PathBuf;

use maia_displays::displays::Displays;
use maia_displays::rpc::{DisplaysService, Hub};
use maia_displays::store::{self, Store};
use maia_displays::backend::{BackendEvent, BackendInfo, Command};
use maia_displays::{fake, kde, wlr};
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

type BackendTask = std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>;

/// The backend asked for ("auto": the compositor's own); without one, nothing to configure
fn start_backend(
    backend: &str,
    events: mpsc::UnboundedSender<BackendEvent>,
    commands: mpsc::UnboundedReceiver<Command>,
) -> (BackendInfo, BackendTask) {
    match backend {
        fake::NAME | fake::NAME_KDE => {
            let remembers = backend == fake::NAME_KDE;
            return (fake::info(remembers), Box::pin(fake::run(remembers, events, commands)));
        }
        _ => {}
    }
    let mut errors = Vec::new();
    if backend == kde::NAME || backend == "auto" {
        match kde::connect() {
            Ok(session) => return (kde::info(), Box::pin(kde::run(session, events, commands))),
            Err(error) => errors.push(error.to_string()),
        }
    }
    if backend == wlr::NAME || backend == "auto" {
        match wlr::connect() {
            Ok(session) => return (wlr::info(), Box::pin(wlr::run(session, events, commands))),
            Err(error) => errors.push(error.to_string()),
        }
    }
    eprintln!("maia-displays-service: {}; the screens are configured by the compositor's own tools", errors.join("; "));
    (BackendInfo::none(), Box::pin(std::future::pending()))
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let backend = std::env::var("MAIA_DISPLAYS_BACKEND").unwrap_or_else(|_| "auto".into());
    let known = ["auto", kde::NAME, wlr::NAME, fake::NAME, fake::NAME_KDE];
    if !known.contains(&backend.as_str()) {
        return Err(format!("unknown backend \"{backend}\" ({})", known.join(", ")).into());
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

            let (info, backend_task) = start_backend(&backend, event_sender, commands);
            // KWin remembers the layouts itself: no file of ours
            let store = if info.compositor_remembers { Store::in_memory() } else { store };
            let hub = Hub::new(Displays::new(&info, store), command_sender);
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
