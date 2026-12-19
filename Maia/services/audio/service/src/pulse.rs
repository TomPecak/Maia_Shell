//! A connection to the sound server over the PulseAudio protocol (pipewire-pulse, or PulseAudio).
//!
//! The protocol's encoding is the `pulseaudio` crate's; the connection is ours, on tokio: requests
//! are written as they come and each waits for its own reply only, while the replies and the
//! server's events are read as they come (the crate's own client runs a thread of its own and knows
//! neither volumes, streams nor events).
//!
//! A message is a 20-byte descriptor (its payload's length first) and a payload of tagged values;
//! a control message's payload starts with its command and its sequence number (`L` and a u32
//! each), which is all the reader needs to hand a reply to its request.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CString;
use std::fmt;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pulseaudio::protocol::{self, Command, CommandReply};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::{mpsc, oneshot};

/// A whole message: its descriptor and its payload
pub type Frame = Vec<u8>;

/// Larger messages are not the server's (a list of every device is a few kB)
const MAX_PAYLOAD: usize = 16 * 1024 * 1024;
const TAG_ERROR: u32 = 0;
const TAG_REPLY: u32 = 2;
const TAG_SUBSCRIBE_EVENT: u32 = 66;
/// A control message's channel (audio data has a stream's)
const CONTROL: u32 = u32::MAX;

#[derive(Debug, Clone, PartialEq)]
pub enum PulseError {
    /// The server refused (its error, for logs)
    Server(String),
    /// A message that could not be read or written
    Protocol(String),
    /// The connection is gone
    Closed,
}

impl fmt::Display for PulseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PulseError::Server(message) => write!(f, "the sound server refused: {message}"),
            PulseError::Protocol(message) => write!(f, "sound server protocol: {message}"),
            PulseError::Closed => write!(f, "the sound server connection is gone"),
        }
    }
}

impl std::error::Error for PulseError {}

impl From<protocol::ProtocolError> for PulseError {
    fn from(error: protocol::ProtocolError) -> Self {
        match error {
            protocol::ProtocolError::ServerError(error) => PulseError::Server(format!("{error:?}")),
            error => PulseError::Protocol(error.to_string()),
        }
    }
}

/// The server's socket: $PULSE_SERVER (unix:…), else $XDG_RUNTIME_DIR/pulse/native
pub fn socket_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var("PULSE_SERVER").ok().and_then(|s| s.strip_prefix("unix:").map(PathBuf::from)) {
        return Some(path);
    }
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("pulse").join("native"))
}

/// The cookie PulseAudio asks for ($PULSE_COOKIE, ~/.config/pulse/cookie); pipewire-pulse asks
/// for none
async fn cookie() -> Vec<u8> {
    let path = std::env::var_os("PULSE_COOKIE").map(PathBuf::from).or_else(|| {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|config| config.join("pulse").join("cookie"))
    });
    match path {
        Some(path) => tokio::fs::read(path).await.unwrap_or_default(),
        None => Vec::new(),
    }
}

/// The command and the sequence number at the head of a control message's payload
fn head(frame: &[u8]) -> Option<(u32, u32)> {
    let payload = frame.get(protocol::DESCRIPTOR_SIZE..)?;
    if payload.len() < 10 || payload[0] != b'L' || payload[5] != b'L' {
        return None;
    }
    let tag = u32::from_be_bytes(payload[1..5].try_into().ok()?);
    let seq = u32::from_be_bytes(payload[6..10].try_into().ok()?);
    Some((tag, seq))
}

fn channel(frame: &[u8]) -> u32 {
    frame.get(4..8).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes).unwrap_or(CONTROL)
}

/// One whole message from the socket
pub async fn read_frame(reader: &mut (impl AsyncRead + Unpin)) -> io::Result<Frame> {
    let mut frame = vec![0u8; protocol::DESCRIPTOR_SIZE];
    reader.read_exact(&mut frame).await?;
    let length = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]) as usize;
    if length > MAX_PAYLOAD {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("a message of {length} bytes")));
    }
    frame.resize(protocol::DESCRIPTOR_SIZE + length, 0);
    reader.read_exact(&mut frame[protocol::DESCRIPTOR_SIZE..]).await?;
    Ok(frame)
}

pub fn encode(seq: u32, command: &Command, version: u16) -> Result<Frame, PulseError> {
    let mut frame = Vec::new();
    protocol::write_command_message(&mut frame, seq, command, version)?;
    Ok(frame)
}

/// A reply's payload, or the server's error
fn decode<T: CommandReply>(frame: &[u8], version: u16) -> Result<T, PulseError> {
    Ok(protocol::read_reply_message::<T>(&mut Cursor::new(frame), version)?.1)
}

/// A reply with no payload (an acknowledgement), or the server's error
fn status(frame: &[u8]) -> Result<(), PulseError> {
    match head(frame) {
        Some((TAG_REPLY, _)) => Ok(()),
        Some((TAG_ERROR, _)) => {
            let payload = &frame[protocol::DESCRIPTOR_SIZE..];
            let code = payload.get(11..15).and_then(|b| b.try_into().ok()).map(u32::from_be_bytes).unwrap_or(0);
            Err(PulseError::Server(format!("error {code}")))
        }
        _ => Err(PulseError::Protocol("not a reply".into())),
    }
}

/// A request on the socket before the connection runs (the handshake)
async fn roundtrip<T: CommandReply>(stream: &mut UnixStream, seq: u32, command: &Command, version: u16) -> Result<T, PulseError> {
    stream.write_all(&encode(seq, command, version)?).await.map_err(|_| PulseError::Closed)?;
    let frame = read_frame(stream).await.map_err(|_| PulseError::Closed)?;
    decode(&frame, version)
}

struct Inner {
    version: u16,
    next_seq: Cell<u32>,
    pending: RefCell<HashMap<u32, oneshot::Sender<Frame>>>,
    writer: mpsc::UnboundedSender<Frame>,
}

/// A connection; clones share it. Gone when the server goes: requests answer Closed, and the
/// events' channel ends.
#[derive(Clone)]
pub struct Connection {
    inner: Rc<Inner>,
}

impl Connection {
    /// Connects, introduces itself as `name` and subscribes to every change of devices, streams,
    /// cards and the server; the changes come through the returned channel. In a LocalSet.
    pub async fn connect(path: &Path, name: &str) -> Result<(Connection, mpsc::UnboundedReceiver<protocol::SubscriptionEvent>), PulseError> {
        let mut stream = UnixStream::connect(path).await.map_err(|_| PulseError::Closed)?;
        let auth = protocol::AuthParams { version: protocol::MAX_VERSION, supports_shm: false, supports_memfd: false, cookie: cookie().await };
        let reply: protocol::AuthReply = roundtrip(&mut stream, 0, &Command::Auth(auth), protocol::MAX_VERSION).await?;
        let version = reply.version.min(protocol::MAX_VERSION);
        let mut props = protocol::Props::new();
        props.set(protocol::Prop::ApplicationName, CString::new(name).unwrap_or_default());
        props.set(protocol::Prop::ApplicationProcessId, CString::new(std::process::id().to_string()).unwrap_or_default());
        let _: protocol::SetClientNameReply = roundtrip(&mut stream, 1, &Command::SetClientName(props), version).await?;

        let (mut reader, mut write_half) = stream.into_split();
        let (writer, mut outgoing) = mpsc::unbounded_channel::<Frame>();
        let (events_sender, events) = mpsc::unbounded_channel();
        let inner = Rc::new(Inner { version, next_seq: Cell::new(2), pending: RefCell::new(HashMap::new()), writer });

        tokio::task::spawn_local(async move {
            while let Some(frame) = outgoing.recv().await {
                if write_half.write_all(&frame).await.is_err() {
                    break;
                }
            }
        });
        let weak = Rc::downgrade(&inner);
        tokio::task::spawn_local(async move {
            while let Ok(frame) = read_frame(&mut reader).await {
                let Some(inner) = weak.upgrade() else { break };
                if channel(&frame) != CONTROL {
                    continue;
                }
                match head(&frame) {
                    Some((TAG_REPLY | TAG_ERROR, seq)) => {
                        if let Some(reply) = inner.pending.borrow_mut().remove(&seq) {
                            let _ = reply.send(frame);
                        }
                    }
                    Some((TAG_SUBSCRIBE_EVENT, _)) => {
                        if let Ok((_, Command::SubscribeEvent(event))) = protocol::read_command_message(&mut Cursor::new(&frame), version) {
                            let _ = events_sender.send(event);
                        }
                    }
                    _ => {}
                }
            }
            // Gone: every request waiting answers Closed, the events' channel ends
            if let Some(inner) = weak.upgrade() {
                inner.pending.borrow_mut().clear();
            }
        });

        let connection = Connection { inner };
        let mask = protocol::SubscriptionMask::SINK
            | protocol::SubscriptionMask::SOURCE
            | protocol::SubscriptionMask::SINK_INPUT
            | protocol::SubscriptionMask::SERVER
            | protocol::SubscriptionMask::CARD;
        connection.ack(Command::Subscribe(mask)).await?;
        Ok((connection, events))
    }

    async fn send(&self, command: Command) -> Result<Frame, PulseError> {
        let seq = self.inner.next_seq.get();
        self.inner.next_seq.set(seq.wrapping_add(1) % (u32::MAX - 1));
        let frame = encode(seq, &command, self.inner.version)?;
        let (reply, answer) = oneshot::channel();
        self.inner.pending.borrow_mut().insert(seq, reply);
        if self.inner.writer.send(frame).is_err() {
            self.inner.pending.borrow_mut().remove(&seq);
            return Err(PulseError::Closed);
        }
        answer.await.map_err(|_| PulseError::Closed)
    }

    /// A request with a reply
    pub async fn request<T: CommandReply>(&self, command: Command) -> Result<T, PulseError> {
        let frame = self.send(command).await?;
        decode(&frame, self.inner.version)
    }

    /// A request answered by an acknowledgement
    pub async fn ack(&self, command: Command) -> Result<(), PulseError> {
        let frame = self.send(command).await?;
        status(&frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_messages_head() {
        let frame = encode(7, &Command::GetSinkInfoList, protocol::MAX_VERSION).unwrap();
        assert_eq!(head(&frame), Some((protocol::CommandTag::GetSinkInfoList as u32, 7)));
        assert_eq!(channel(&frame), CONTROL);
        assert_eq!(head(&frame[..10]), None);
    }

    #[test]
    fn replies_and_errors() {
        let mut ack = Vec::new();
        protocol::write_ack_message(&mut ack, 3).unwrap();
        assert_eq!(status(&ack), Ok(()));
        let mut error = Vec::new();
        protocol::write_error(&mut error, 3, &protocol::PulseError::NoEntity).unwrap();
        assert!(matches!(status(&error), Err(PulseError::Server(_))));
    }
}
