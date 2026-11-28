//! `cargo run --example launch -- <desktop entry id> [file…]`: starts an application through the
//! apps service of the session ($MAIA_APPS_SOCKET, or the default socket) and prints its answer.
//! For trying the service by hand.

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp::Side, twoparty};
use futures::AsyncReadExt;
use maia_apps::apps_capnp::app_service;
use tokio_util::compat::TokioAsyncReadCompatExt;

fn socket() -> String {
    std::env::var("MAIA_APPS_SOCKET").unwrap_or_else(|_| {
        let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
        format!("{runtime}/maia/apps-{}.sock", display.rsplit('/').next().unwrap_or("wayland-0"))
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((app, files)) = args.split_first() else {
        eprintln!("usage: launch <desktop entry id> [file…]");
        std::process::exit(2);
    };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, async {
        let stream = tokio::net::UnixStream::connect(socket()).await.expect("the apps service");
        let (reader, writer) = stream.compat().split();
        let network =
            twoparty::VatNetwork::new(futures::io::BufReader::new(reader), futures::io::BufWriter::new(writer), Side::Client, Default::default());
        let mut rpc = RpcSystem::new(Box::new(network), None);
        let service: app_service::Client = rpc.bootstrap(Side::Server);
        tokio::task::spawn_local(async move {
            let _ = rpc.await;
        });
        let mut request = service.launch_request();
        request.get().set_app(app);
        let mut list = request.get().init_uris(files.len() as u32);
        for (i, f) in files.iter().enumerate() {
            list.set(i as u32, f);
        }
        let reply = request.send().promise.await.expect("an answer");
        let result = reply.get().unwrap().get_result().unwrap();
        if result.get_ok() {
            println!("started");
        } else {
            println!("refused: {}", result.get_message().unwrap().to_str().unwrap());
        }
    });
}
