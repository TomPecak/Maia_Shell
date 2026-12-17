//! What the compositor backends (wlr.rs, kde.rs) share: a Wayland connection driven by tokio.
//!
//! The Wayland socket is watched through a descriptor of its own: a dup of the connection's socket
//! made into a tokio UnixStream (only its readiness is used; wayland-client reads), so the backend
//! shares the thread with Cap'n Proto without unsafe code (tokio's AsyncFd needs it). Events are
//! dispatched as they come, commands executed as they come: nothing waits for the other.

use std::error::Error;
use std::io::ErrorKind;

use tokio::io::Interest;
use tokio::net::UnixStream;
use tokio::sync::mpsc;
use wayland_client::backend::WaylandError;
use wayland_client::{Connection, EventQueue, QueueHandle};

use crate::backend::{BackendEvent, Command};

/// A backend's state: the protocol's objects, what it reports, what it waits for
pub trait Protocol: Sized + 'static {
    /// What the events dispatched so far made known (the screens, whole)
    fn take_events(&mut self) -> Vec<BackendEvent>;
    fn execute(&mut self, command: Command, qh: &QueueHandle<Self>);
    /// The connection ended: every answer still waited for is Unavailable
    fn abandon(&mut self);
}

/// A connection to the compositor with the protocol, ready to run
pub struct Session<S> {
    pub connection: Connection,
    pub queue: EventQueue<S>,
    pub state: S,
}

/// Runs until the connection ends or `events` is closed
pub async fn run<S: Protocol>(mut session: Session<S>, events: mpsc::UnboundedSender<BackendEvent>, mut commands: mpsc::UnboundedReceiver<Command>) {
    let socket = session.connection.backend().poll_fd().try_clone_to_owned().and_then(|fd| {
        let stream = std::os::unix::net::UnixStream::from(fd);
        stream.set_nonblocking(true)?;
        UnixStream::from_std(stream)
    });
    match socket {
        Ok(socket) => {
            if let Err(error) = serve(&mut session, &socket, &events, &mut commands).await {
                eprintln!("maia-displays-service: the compositor connection ended: {error}");
            }
        }
        Err(error) => eprintln!("maia-displays-service: watching the compositor connection: {error}"),
    }
    session.state.abandon();
}

async fn serve<S: Protocol>(
    session: &mut Session<S>,
    socket: &UnixStream,
    events: &mpsc::UnboundedSender<BackendEvent>,
    commands: &mut mpsc::UnboundedReceiver<Command>,
) -> Result<(), Box<dyn Error>> {
    let qh = session.queue.handle();
    loop {
        session.queue.dispatch_pending(&mut session.state)?;
        for event in session.state.take_events() {
            if events.send(event).is_err() {
                return Ok(());
            }
        }
        match session.connection.flush() {
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            other => other?,
        }
        // Events already read but not dispatched yet: dispatch them first
        let Some(guard) = session.queue.prepare_read() else { continue };
        tokio::select! {
            ready = socket.readable() => {
                ready?;
                // WouldBlock from the read clears tokio's readiness of the socket (try_io)
                let read = socket.try_io(Interest::READABLE, || match guard.read() {
                    Ok(count) => Ok(count),
                    Err(WaylandError::Io(error)) => Err(error),
                    Err(error) => Err(std::io::Error::other(error.to_string())),
                });
                match read {
                    Ok(_) => {}
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {}
                    Err(error) => return Err(error.into()),
                }
            }
            command = commands.recv() => {
                drop(guard);
                match command {
                    Some(command) => session.state.execute(command, &qh),
                    None => return Ok(()),
                }
            }
        }
    }
}
