//! maia-apps-service: the applications of a Maia session and what opens what.
//!
//! Started by the session service (session.toml). Ends on SIGTERM or Ctrl+C. One instance per
//! session: the name of its socket contains $WAYLAND_DISPLAY, so a nested development session gets
//! its own.
//!
//! Socket: $MAIA_APPS_SOCKET or $XDG_RUNTIME_DIR/maia/apps-$WAYLAND_DISPLAY.sock (AppService)

use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use maia_apps::favorites;
use maia_apps::index::{self, Dirs};
use maia_apps::pins;
use maia_apps::rpc::{self, Favorites, Hub, Pins, Service};
use maia_apps::starter::Starter;
use maia_mime::MimeDb;
use tokio::signal::unix::{SignalKind, signal};

fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("maia")
}

/// The name of the session's display (WAYLAND_DISPLAY may be an absolute path)
fn display() -> String {
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    display.rsplit('/').next().unwrap_or("wayland-0").to_string()
}

fn socket_path() -> PathBuf {
    match std::env::var_os("MAIA_APPS_SOCKET") {
        Some(path) => PathBuf::from(path),
        None => runtime_dir().join(format!("apps-{}.sock", display())),
    }
}

/// Takes over the socket path, unless another service still answers there
fn bind(path: &Path) -> std::io::Result<tokio::net::UnixListener> {
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    }
    if std::os::unix::net::UnixStream::connect(path).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            format!("another maia-apps-service already serves {}", path.display()),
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
            eprintln!("maia-apps-service: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn accept(listener: tokio::net::UnixListener, bootstrap: capnp::capability::Client) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => rpc::serve(stream, bootstrap.clone()),
            Err(error) => eprintln!("maia-apps-service: accept: {error}"),
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // The type database and the applications first (a few ms, on a blocking thread)
    let dirs = Dirs::from_env();
    let settings = favorites::settings_dir(&dirs.config_home);
    let (mime, apps, favorites, pinned) = {
        let (dirs, settings) = (dirs.clone(), settings.clone());
        tokio::task::spawn_blocking(move || {
            (
                MimeDb::load(&dirs.data, dirs.languages.clone()),
                index::scan(&dirs),
                favorites::at_start(&settings),
                pins::at_start(&settings),
            )
        })
        .await?
    };
    let count = apps.apps.len();

    let path = socket_path();
    let listener = bind(&path)?;
    // At the end the socket is removed only if it is still ours (not of a newer instance)
    let inode = std::fs::metadata(&path)?.ino();
    let starter = Rc::new(Starter::from_env());
    eprintln!(
        "maia-apps-service {} serves {}; {count} applications, started by {}",
        env!("CARGO_PKG_VERSION"),
        path.display(),
        starter.describe()
    );

    let local = tokio::task::LocalSet::new();
    let result = local
        .run_until(async {
            let favorites = Favorites { list: favorites, file: favorites::file(&settings) };
            let pinned = Pins { lists: pinned, file: pins::file(&settings) };
            let hub = Hub::new(dirs, Arc::new(mime), apps, favorites, pinned);
            Hub::watch(&hub);
            let service = Service::client(hub, starter);
            let mut terminate = signal(SignalKind::terminate())?;
            tokio::select! {
                _ = accept(listener, service.client) => {}
                _ = tokio::signal::ctrl_c() => {}
                _ = terminate.recv() => {}
            }
            Ok::<(), Box<dyn std::error::Error>>(())
        })
        .await;

    if std::fs::metadata(&path).map(|m| m.ino()).ok() == Some(inode) {
        let _ = std::fs::remove_file(&path);
    }
    result
}
