//! maia-files-service: the user's files for a Maia session.
//!
//! Started by the session service (session.toml). Ends on SIGTERM or Ctrl+C. One instance per
//! session: the name of its socket contains $WAYLAND_DISPLAY, so a nested development session gets
//! its own.
//!
//! Socket: $MAIA_FILES_SOCKET or $XDG_RUNTIME_DIR/maia/files-$WAYLAND_DISPLAY.sock (FileService)

use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use maia_files::Context;
use maia_files::rpc::{self, Service};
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
    match std::env::var_os("MAIA_FILES_SOCKET") {
        Some(path) => PathBuf::from(path),
        None => runtime_dir().join(format!("files-{}.sock", display())),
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
            format!("another maia-files-service already serves {}", path.display()),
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
            eprintln!("maia-files-service: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn accept(listener: tokio::net::UnixListener, bootstrap: capnp::capability::Client) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => rpc::serve(stream, bootstrap.clone()),
            Err(error) => eprintln!("maia-files-service: accept: {error}"),
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    // The type database first (a few ms, on a blocking thread): every entry needs it
    let context = Arc::new(tokio::task::spawn_blocking(Context::load).await?);

    let path = socket_path();
    let listener = bind(&path)?;
    // At the end the socket is removed only if it is still ours (not of a newer instance)
    let inode = std::fs::metadata(&path)?.ino();
    eprintln!("maia-files-service {} serves {}", env!("CARGO_PKG_VERSION"), path.display());

    let local = tokio::task::LocalSet::new();
    let result = local
        .run_until(async {
            let service = Service::client(context);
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
