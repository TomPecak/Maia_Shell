//! Who starts the applications: the session (maia-session-service, startApp over its socket
//! $MAIA_SESSION_SOCKET), which keeps them on its list and ends them with the session; or, without
//! a session (tests, a program outside Maia), the service itself.

use std::cell::RefCell;
use std::path::PathBuf;

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp::Side, twoparty};
use futures::AsyncReadExt;
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::launch::{self, Start};
use crate::session_capnp::{ErrorCode, session_service};

pub enum Starter {
    Here,
    Session { socket: PathBuf, client: RefCell<Option<session_service::Client>> },
}

impl Starter {
    pub fn from_env() -> Starter {
        match std::env::var_os("MAIA_SESSION_SOCKET").filter(|s| !s.is_empty()) {
            Some(socket) => Starter::Session { socket: PathBuf::from(socket), client: RefCell::new(None) },
            None => Starter::Here,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Starter::Here => "itself (no session)".into(),
            Starter::Session { socket, .. } => format!("the session at {}", socket.display()),
        }
    }

    /// Starts every process; the first failure is the answer
    pub async fn start(&self, starts: Vec<Start>) -> Result<(), String> {
        for start in &starts {
            match self {
                Starter::Here => launch::spawn_here(start)?,
                Starter::Session { socket, client } => {
                    let answer = match ask(socket, client, start).await {
                        Ok(answer) => answer,
                        // Once more with a new connection when the old one is gone
                        Err(Retry) => {
                            client.replace(None);
                            ask(socket, client, start).await.unwrap_or_else(|Retry| Err("The session does not answer".into()))
                        }
                    };
                    answer?;
                }
            }
        }
        Ok(())
    }
}

/// Asks the session to start one process: its answer, or Retry when the connection is gone
async fn ask(socket: &PathBuf, client: &RefCell<Option<session_service::Client>>, start: &Start) -> Result<Result<(), String>, Retry> {
        let existing = client.borrow().clone();
    let service = match existing {
            Some(service) => service,
            None => {
                let service = connect(socket).await.map_err(|_| Retry)?;
                client.replace(Some(service.clone()));
                service
            }
        };
        let mut request = service.start_app_request();
        request.get().set_app_id(&start.app_id);
        {
            let mut command = request.get().init_command(start.command.len() as u32);
            for (i, word) in start.command.iter().enumerate() {
                command.set(i as u32, word);
            }
        }
        {
            let mut environment = request.get().init_environment(start.environment.len() as u32);
            for (i, (name, value)) in start.environment.iter().enumerate() {
                let mut variable = environment.reborrow().get(i as u32);
                variable.set_name(name);
                variable.set_value(value);
            }
        }
        request.get().set_working_directory(&start.working_directory);
        let reply = request.send().promise.await.map_err(|_| Retry)?;
        let result = reply.get().and_then(|r| r.get_result()).map_err(|_| Retry)?;
        Ok(match result.get_error() {
            Ok(ErrorCode::None) => Ok(()),
            Ok(ErrorCode::Busy) => Err("The session is not running".into()),
            Ok(ErrorCode::NotFound) => Err(format!("“{}” is not installed", start.command[0])),
            _ => Err(format!(
                "“{}” did not start: {}",
                start.command[0],
                result.get_message().ok().and_then(|m| m.to_str().ok()).unwrap_or("")
            )),
        })
}

/// The connection is gone: ask again with a new one
struct Retry;

async fn connect(socket: &PathBuf) -> std::io::Result<session_service::Client> {
    let stream = tokio::net::UnixStream::connect(socket).await?;
    let (reader, writer) = stream.compat().split();
    let network = twoparty::VatNetwork::new(futures::io::BufReader::new(reader), futures::io::BufWriter::new(writer), Side::Client, Default::default());
    let mut rpc = RpcSystem::new(Box::new(network), None);
    let client: session_service::Client = rpc.bootstrap(Side::Server);
    tokio::task::spawn_local(async move {
        let _ = rpc.await;
    });
    Ok(client)
}
