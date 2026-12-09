//! The service as a program meets it: started with data and config directories of its own (fake
//! applications: scripts that write what they got), a client over Cap'n Proto.

use std::cell::RefCell;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::rc::Rc;
use std::time::{Duration, Instant};

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp::Side, twoparty};
use futures::AsyncReadExt;
use maia_apps::apps_capnp::{app_service, apps_listener, favorites_listener, pins_listener, PinScope};
use tokio_util::compat::TokioAsyncReadCompatExt;

const TIMEOUT: Duration = Duration::from_secs(10);

struct Sandbox {
    root: PathBuf,
    child: Child,
    socket: PathBuf,
}

/// An application whose program writes its arguments and its activation token to <root>/ran-<name>
fn fake_app(root: &Path, id: &str, name: &str, exec_args: &str, mime: &str) {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join(name.to_lowercase());
    std::fs::write(
        &program,
        format!("#!/bin/sh\nprintf '%s\\n' \"token=$XDG_ACTIVATION_TOKEN\" \"$@\" >> '{}/ran-{}'\n", root.display(), name.to_lowercase()),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let applications = root.join("data/applications");
    std::fs::create_dir_all(&applications).unwrap();
    std::fs::write(
        applications.join(id),
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec={} {exec_args}\nMimeType={mime}\n", program.display()),
    )
    .unwrap();
}

impl Sandbox {
    fn start(name: &str) -> Sandbox {
        Sandbox::start_with(name, None)
    }

    /// With a session at `session` (its socket): the session starts the applications
    fn start_with(name: &str, session: Option<&Path>) -> Sandbox {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("apps-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(root.join("files")).unwrap();
        fake_app(&root, "editor.desktop", "Editor", "--edit %F", "text/plain;");
        fake_app(&root, "viewer.desktop", "Viewer", "%u", "image/png;text/plain;");
        fake_app(&root, "browser.desktop", "Browser", "%U", "x-scheme-handler/https;");
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        let socket = runtime.join(format!("mas-test-{}-{name}.sock", std::process::id()));
        let mut command = Command::new(env!("CARGO_BIN_EXE_maia-apps-service"));
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root.join("home"))
            .env("XDG_DATA_HOME", root.join("data"))
            .env("XDG_DATA_DIRS", root.join("system"))
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_CONFIG_DIRS", root.join("system-config"))
            .env("XDG_CURRENT_DESKTOP", "X-Test")
            .env("LANG", "C.UTF-8")
            .env("MAIA_APPS_SOCKET", &socket);
        if let Some(session) = session {
            command.env("MAIA_SESSION_SOCKET", session);
        }
        let child = command
            .spawn()
            .expect("starting maia-apps-service");
        let started = Instant::now();
        while std::os::unix::net::UnixStream::connect(&socket).is_err() {
            assert!(started.elapsed() < TIMEOUT, "the service did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        Sandbox { root, child, socket }
    }

    async fn connect(&self) -> app_service::Client {
        let stream = tokio::net::UnixStream::connect(&self.socket).await.unwrap();
        let (reader, writer) = stream.compat().split();
        let network =
            twoparty::VatNetwork::new(futures::io::BufReader::new(reader), futures::io::BufWriter::new(writer), Side::Client, Default::default());
        let mut rpc = RpcSystem::new(Box::new(network), None);
        let client: app_service::Client = rpc.bootstrap(Side::Server);
        tokio::task::spawn_local(async move {
            let _ = rpc.await;
        });
        client
    }

    /// What a fake application wrote, once it wrote it
    async fn ran(&self, app: &str, lines: usize) -> Vec<String> {
        let path = self.root.join(format!("ran-{app}"));
        let started = Instant::now();
        loop {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let got: Vec<String> = text.lines().map(str::to_string).collect();
            if got.len() >= lines {
                return got;
            }
            assert!(started.elapsed() < TIMEOUT, "{app} did not run");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.socket);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn local<F: std::future::Future<Output = ()>>(future: F) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, future);
}

async fn apps_for(apps: &app_service::Client, mime: &str) -> (String, Vec<String>) {
    let mut request = apps.apps_for_request();
    request.get().set_mime_type(mime);
    let reply = request.send().promise.await.unwrap();
    let r = reply.get().unwrap();
    let list = r.get_apps().unwrap().iter().map(|a| a.get_id().unwrap().to_string().unwrap()).collect();
    (r.get_default_app().unwrap().to_string().unwrap(), list)
}

#[test]
fn what_opens_a_type_and_the_users_choice() {
    let sandbox = Sandbox::start("defaults");
    local(async {
        let apps = sandbox.connect().await;
        // No choice yet: the first application of the type
        let (default, list) = apps_for(&apps, "text/plain").await;
        assert_eq!(default, "editor.desktop");
        assert_eq!(list, ["editor.desktop", "viewer.desktop"]);
        // A kind of text: what opens text opens it
        let (default, _) = apps_for(&apps, "text/markdown").await;
        assert_eq!(default, "editor.desktop");

        let mut request = apps.set_default_request();
        request.get().set_mime_type("text/plain");
        request.get().set_app("viewer.desktop");
        let reply = request.send().promise.await.unwrap();
        assert!(reply.get().unwrap().get_result().unwrap().get_ok());
        let (default, list) = apps_for(&apps, "text/plain").await;
        assert_eq!(default, "viewer.desktop");
        assert_eq!(list, ["viewer.desktop", "editor.desktop"]);
        let written = std::fs::read_to_string(sandbox.root.join("config/mimeapps.list")).unwrap();
        assert!(written.contains("[Default Applications]\ntext/plain=viewer.desktop;"), "{written}");

        let mut request = apps.set_default_request();
        request.get().set_mime_type("text/plain");
        request.get().set_app("nothing.desktop");
        let reply = request.send().promise.await.unwrap();
        assert!(!reply.get().unwrap().get_result().unwrap().get_ok());
    });
}

#[test]
fn launching_with_files_and_a_token() {
    let sandbox = Sandbox::start("launch");
    let a = sandbox.root.join("files/a b.txt");
    let b = sandbox.root.join("files/b.txt");
    std::fs::write(&a, "a").unwrap();
    std::fs::write(&b, "b").unwrap();
    local(async {
        let apps = sandbox.connect().await;
        let mut request = apps.launch_request();
        request.get().set_app("editor.desktop");
        {
            let mut uris = request.get().init_uris(2);
            uris.set(0, a.to_str().unwrap());
            uris.set(1, format!("file://{}", b.display()).as_str());
        }
        request.get().set_activation_token("token-1");
        let reply = request.send().promise.await.unwrap();
        assert!(reply.get().unwrap().get_result().unwrap().get_ok());
        assert_eq!(sandbox.ran("editor", 4).await, ["token=token-1", "--edit", a.to_str().unwrap(), b.to_str().unwrap()]);

        // One URL at a time (%u): a process for each
        let mut request = apps.launch_request();
        request.get().set_app("viewer.desktop");
        {
            let mut uris = request.get().init_uris(2);
            uris.set(0, a.to_str().unwrap());
            uris.set(1, b.to_str().unwrap());
        }
        request.send().promise.await.unwrap();
        let mut ran = sandbox.ran("viewer", 4).await;
        ran.sort();
        let a_uri = format!("file://{}", a.display()).replace(' ', "%20");
        let b_uri = format!("file://{}", b.display());
        let mut expected = vec!["token=".to_string(), "token=".to_string(), a_uri, b_uri];
        expected.sort();
        assert_eq!(ran, expected);

        let mut request = apps.launch_request();
        request.get().set_app("nothing.desktop");
        let reply = request.send().promise.await.unwrap();
        assert!(!reply.get().unwrap().get_result().unwrap().get_ok());
    });
}

#[test]
fn opening_files_and_urls_with_their_defaults() {
    let sandbox = Sandbox::start("open");
    let text = sandbox.root.join("files/notes.txt");
    std::fs::write(&text, "notes").unwrap();
    local(async {
        let apps = sandbox.connect().await;
        let mut request = apps.open_request();
        {
            let mut uris = request.get().init_uris(3);
            uris.set(0, text.to_str().unwrap());
            uris.set(1, "https://example.org/");
            uris.set(2, sandbox.root.join("files/missing.txt").to_str().unwrap());
        }
        request.get().set_activation_token("t");
        let reply = request.send().promise.await.unwrap();
        let result = reply.get().unwrap().get_result().unwrap();
        // The missing file is reported; the others open
        assert!(!result.get_ok());
        assert!(result.get_message().unwrap().to_str().unwrap().contains("missing.txt"));
        assert_eq!(sandbox.ran("editor", 3).await, ["token=t", "--edit", text.to_str().unwrap()]);
        assert_eq!(sandbox.ran("browser", 2).await, ["token=t", "https://example.org/"]);

        // A folder with no application for folders
        let mut request = apps.open_request();
        request.get().init_uris(1).set(0, sandbox.root.join("files").to_str().unwrap());
        let reply = request.send().promise.await.unwrap();
        let message = reply.get().unwrap().get_result().unwrap().get_message().unwrap().to_string().unwrap();
        assert!(message.contains("No application opens"), "{message}");
    });
}

#[derive(Clone, Default)]
struct Listener(Rc<RefCell<Vec<Vec<String>>>>);

impl apps_listener::Server for Listener {
    async fn apps(self: Rc<Self>, params: apps_listener::AppsParams, _: apps_listener::AppsResults) -> Result<(), capnp::Error> {
        let names = params.get()?.get_apps()?.iter().map(|a| a.get_name().unwrap().to_string().unwrap()).collect();
        self.0.borrow_mut().push(names);
        Ok(())
    }
}

#[test]
fn applications_installed_later_are_seen() {
    let sandbox = Sandbox::start("watch");
    local(async {
        let apps = sandbox.connect().await;
        let listener = Listener::default();
        let mut request = apps.watch_apps_request();
        request.get().set_listener(capnp_rpc::new_client(listener.clone()));
        let _subscription = request.send().promise.await.unwrap();
        let started = Instant::now();
        while listener.0.borrow().is_empty() {
            assert!(started.elapsed() < TIMEOUT);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(listener.0.borrow()[0], ["Browser", "Editor", "Viewer"]);

        fake_app(&sandbox.root, "zebra.desktop", "Zebra", "%F", "image/png;");
        let started = Instant::now();
        while listener.0.borrow().len() < 2 {
            assert!(started.elapsed() < TIMEOUT, "the new application was not seen");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(listener.0.borrow()[1], ["Browser", "Editor", "Viewer", "Zebra"]);
        let (_, list) = apps_for(&apps, "image/png").await;
        assert_eq!(list, ["viewer.desktop", "zebra.desktop"]);

        std::fs::remove_file(sandbox.root.join("data/applications/zebra.desktop")).unwrap();
        let started = Instant::now();
        while listener.0.borrow().len() < 3 {
            assert!(started.elapsed() < TIMEOUT, "the removal was not seen");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(listener.0.borrow()[2], ["Browser", "Editor", "Viewer"]);
    });
}

// --- With a session ---

/// What the fake session was asked to start: (app id, command, environment, working directory)
type Asked = Rc<RefCell<Vec<(String, Vec<String>, Vec<(String, String)>, String)>>>;

/// A session that only says yes to startApp (and writes down what it was asked)
struct FakeSession(Asked);

impl maia_apps::session_capnp::session_service::Server for FakeSession {
    async fn start_app(
        self: Rc<Self>,
        params: maia_apps::session_capnp::session_service::StartAppParams,
        mut results: maia_apps::session_capnp::session_service::StartAppResults,
    ) -> Result<(), capnp::Error> {
        let p = params.get()?;
        let command = p.get_command()?.iter().map(|t| t.unwrap().to_string().unwrap()).collect();
        let environment = p
            .get_environment()?
            .iter()
            .map(|v| (v.get_name().unwrap().to_string().unwrap(), v.get_value().unwrap().to_string().unwrap()))
            .collect();
        self.0.borrow_mut().push((p.get_app_id()?.to_string()?, command, environment, p.get_working_directory()?.to_string()?));
        let mut r = results.get();
        r.reborrow().init_result().set_error(maia_apps::session_capnp::ErrorCode::None);
        r.init_app().set_instance(1);
        Ok(())
    }
}

#[test]
fn the_session_starts_the_applications() {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    let session_socket = runtime.join(format!("mss-test-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&session_socket);
    let listener = std::os::unix::net::UnixListener::bind(&session_socket).unwrap();
    let sandbox = Sandbox::start_with("session", Some(&session_socket));
    let file = sandbox.root.join("files/a.txt");
    std::fs::write(&file, "a").unwrap();
    local(async {
        listener.set_nonblocking(true).unwrap();
        let listener = tokio::net::UnixListener::from_std(listener).unwrap();
        let asked: Asked = Rc::default();
        let session: maia_apps::session_capnp::session_service::Client = capnp_rpc::new_client(FakeSession(asked.clone()));
        tokio::task::spawn_local(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (reader, writer) = stream.compat().split();
                let network = twoparty::VatNetwork::new(
                    futures::io::BufReader::new(reader),
                    futures::io::BufWriter::new(writer),
                    Side::Server,
                    Default::default(),
                );
                let rpc = RpcSystem::new(Box::new(network), Some(session.clone().client));
                tokio::task::spawn_local(async move {
                    let _ = rpc.await;
                });
            }
        });

        let apps = sandbox.connect().await;
        let mut request = apps.open_request();
        request.get().init_uris(1).set(0, file.to_str().unwrap());
        request.get().set_activation_token("tok-9");
        let reply = request.send().promise.await.unwrap();
        assert!(reply.get().unwrap().get_result().unwrap().get_ok());
        let asked = asked.borrow();
        assert_eq!(asked.len(), 1);
        let (id, command, environment, _) = &asked[0];
        assert_eq!(id, "editor.desktop");
        assert_eq!(command, &[sandbox.root.join("bin/editor").to_str().unwrap(), "--edit", file.to_str().unwrap()]);
        assert!(environment.contains(&("XDG_ACTIVATION_TOKEN".to_string(), "tok-9".to_string())));
    });
    // The service did not start it itself
    assert!(!sandbox.root.join("ran-editor").exists());
    let _ = std::fs::remove_file(&session_socket);
}

// --- Terminals ---

/// A terminal whose program writes its arguments and its working directory to <root>/ran-<program>
fn fake_terminal(root: &Path, id: &str, program: &str) {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let path = bin.join(program);
    std::fs::write(&path, format!("#!/bin/sh\nprintf '%s\\n' \"pwd=$(pwd)\" \"$@\" >> '{}/ran-{program}'\n", root.display())).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("data/applications").join(id),
        format!("[Desktop Entry]\nType=Application\nName={program}\nExec={}\nCategories=System;TerminalEmulator;\n", path.display()),
    )
    .unwrap();
}

#[test]
fn terminals_the_default_one_and_what_runs_in_it() {
    let sandbox = Sandbox::start("terminals");
    fake_terminal(&sandbox.root, "org.kde.konsole.desktop", "konsole");
    fake_terminal(&sandbox.root, "org.example.term.desktop", "someterm");
    // A program for the terminal
    std::fs::write(
        sandbox.root.join("data/applications/top.desktop"),
        "[Desktop Entry]\nType=Application\nName=Top\nExec=sh -c top\nTerminal=true\n",
    )
    .unwrap();
    let folder = sandbox.root.join("files");
    local(async {
        let apps = sandbox.connect().await;
        // Seen once the index has the new entries
        let started = Instant::now();
        let terminals = loop {
            let reply = apps.terminals_request().send().promise.await.unwrap();
            let r = reply.get().unwrap();
            let list: Vec<String> = r.get_terminals().unwrap().iter().map(|a| a.get_id().unwrap().to_string().unwrap()).collect();
            if list.len() == 2 {
                break (list, r.get_default_terminal().unwrap().to_string().unwrap());
            }
            assert!(started.elapsed() < TIMEOUT, "the terminals were not seen");
            tokio::time::sleep(Duration::from_millis(50)).await;
        };
        assert_eq!(terminals.1, "org.kde.konsole.desktop");

        let mut request = apps.open_terminal_request();
        request.get().set_folder(folder.to_str().unwrap());
        request.get().set_activation_token("tok");
        let reply = request.send().promise.await.unwrap();
        assert!(reply.get().unwrap().get_result().unwrap().get_ok());
        assert_eq!(sandbox.ran("konsole", 3).await, [format!("pwd={}", folder.display()), "--workdir".into(), folder.display().to_string()]);

        // A Terminal=true application runs in the default terminal
        let mut request = apps.launch_request();
        request.get().set_app("top.desktop");
        request.send().promise.await.unwrap();
        // pwd, then "-e" and the program's command line
        let ran = sandbox.ran("konsole", 8).await;
        assert_eq!(ran[4..8], ["-e", "/usr/bin/sh", "-c", "top"]);

        // The user's choice, in kdeglobals
        let mut request = apps.set_default_terminal_request();
        request.get().set_app("org.example.term.desktop");
        let reply = request.send().promise.await.unwrap();
        assert!(reply.get().unwrap().get_result().unwrap().get_ok());
        let kdeglobals = std::fs::read_to_string(sandbox.root.join("config/kdeglobals")).unwrap();
        assert!(kdeglobals.contains("TerminalService=org.example.term.desktop"), "{kdeglobals}");
        let mut request = apps.open_terminal_request();
        request.get().set_folder(folder.to_str().unwrap());
        request.send().promise.await.unwrap();
        // An unknown terminal gets the folder as its working directory only
        assert_eq!(sandbox.ran("someterm", 1).await, [format!("pwd={}", folder.display())]);

        let mut request = apps.set_default_terminal_request();
        request.get().set_app("top.desktop");
        let reply = request.send().promise.await.unwrap();
        assert!(!reply.get().unwrap().get_result().unwrap().get_ok());
    });
}

#[derive(Clone, Default)]
struct FavoritesSeen(Rc<RefCell<Vec<Vec<String>>>>);

impl favorites_listener::Server for FavoritesSeen {
    async fn favorites(self: Rc<Self>, params: favorites_listener::FavoritesParams, _: favorites_listener::FavoritesResults) -> Result<(), capnp::Error> {
        let ids = params.get()?.get_apps()?.iter().map(|a| a.unwrap().to_string().unwrap()).collect();
        self.0.borrow_mut().push(ids);
        Ok(())
    }
}

impl FavoritesSeen {
    async fn now(&self, expected: &[&str]) {
        let started = Instant::now();
        while self.0.borrow().last().map(|l| l.as_slice() != expected).unwrap_or(true) {
            assert!(started.elapsed() < TIMEOUT, "favourites {:?}, not {expected:?}", self.0.borrow().last());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

async fn add_favorite(apps: &app_service::Client, app: &str, before: &str) -> bool {
    let mut request = apps.add_favorite_request();
    request.get().set_app(app);
    request.get().set_before(before);
    request.send().promise.await.unwrap().get().unwrap().get_result().unwrap().get_ok()
}

#[test]
fn favourites() {
    let settings = |root: &Path| root.join("config/maia").join(maia_apps::settings::MAIA_VERSION);
    let sandbox = Sandbox::start("favorites");
    local(async {
        let apps = sandbox.connect().await;
        let seen = FavoritesSeen::default();
        let mut request = apps.watch_favorites_request();
        request.get().set_listener(capnp_rpc::new_client(seen.clone()));
        let _subscription = request.send().promise.await.unwrap();
        // None at first, nothing written
        seen.now(&[]).await;
        assert!(!settings(&sandbox.root).join("maia-apps-service.json").exists());
        assert!(add_favorite(&apps, "viewer.desktop", "").await);
        assert!(add_favorite(&apps, "editor.desktop", "").await);
        seen.now(&["viewer.desktop", "editor.desktop"]).await;

        assert!(add_favorite(&apps, "browser.desktop", "editor.desktop").await);
        seen.now(&["viewer.desktop", "browser.desktop", "editor.desktop"]).await;
        // Already one: moved (to the end)
        assert!(add_favorite(&apps, "viewer.desktop", "").await);
        seen.now(&["browser.desktop", "editor.desktop", "viewer.desktop"]).await;
        assert!(!add_favorite(&apps, "missing.desktop", "").await);
        // Two at once: neither is lost (each change starts from the one before)
        let (a, b) = futures::join!(add_favorite(&apps, "browser.desktop", ""), add_favorite(&apps, "editor.desktop", "browser.desktop"));
        assert!(a && b);
        seen.now(&["viewer.desktop", "editor.desktop", "browser.desktop"]).await;
        assert!(add_favorite(&apps, "browser.desktop", "editor.desktop").await);
        seen.now(&["viewer.desktop", "browser.desktop", "editor.desktop"]).await;

        let mut request = apps.remove_favorite_request();
        request.get().set_app("browser.desktop");
        assert!(request.send().promise.await.unwrap().get().unwrap().get_result().unwrap().get_ok());
        seen.now(&["viewer.desktop", "editor.desktop"]).await;

        // Saved in the service's own file
        let saved = std::fs::read_to_string(settings(&sandbox.root).join("maia-apps-service.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(value["favorites"], serde_json::json!(["viewer.desktop", "editor.desktop"]));
    });
}

#[derive(Clone, Default)]
struct PinsSeen(Rc<RefCell<Vec<Vec<String>>>>);

impl pins_listener::Server for PinsSeen {
    async fn pins(self: Rc<Self>, params: pins_listener::PinsParams, _: pins_listener::PinsResults) -> Result<(), capnp::Error> {
        let ids = params.get()?.get_apps()?.iter().map(|a| a.unwrap().to_string().unwrap()).collect();
        self.0.borrow_mut().push(ids);
        Ok(())
    }
}

impl PinsSeen {
    async fn now(&self, expected: &[&str]) {
        let started = Instant::now();
        while self.0.borrow().last().map(|l| l.as_slice() != expected).unwrap_or(true) {
            assert!(started.elapsed() < TIMEOUT, "pinned {:?}, not {expected:?}", self.0.borrow().last());
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    fn lists(&self) -> usize {
        self.0.borrow().len()
    }
}

fn set_list(mut list: maia_apps::apps_capnp::pin_list::Builder, scope: PinScope, frontend: &str, panel: &str) {
    list.set_scope(scope);
    list.set_frontend(frontend);
    list.set_panel(panel);
}

/// (the subscription, what the listener heard); Err: the watch was refused
async fn watch_pins(
    apps: &app_service::Client,
    scope: PinScope,
    frontend: &str,
    panel: &str,
    defaults: &[&[&str]],
) -> Result<(maia_apps::apps_capnp::subscription::Client, PinsSeen), capnp::Error> {
    let seen = PinsSeen::default();
    let mut request = apps.watch_pins_request();
    set_list(request.get().init_list(), scope, frontend, panel);
    {
        let mut groups = request.get().init_defaults(defaults.len() as u32);
        for (i, group) in defaults.iter().enumerate() {
            let mut ids = groups.reborrow().init(i as u32, group.len() as u32);
            for (j, id) in group.iter().enumerate() {
                ids.set(j as u32, id);
            }
        }
    }
    request.get().set_listener(capnp_rpc::new_client(seen.clone()));
    let reply = request.send().promise.await?;
    Ok((reply.get()?.get_subscription()?, seen))
}

async fn pin(apps: &app_service::Client, frontend: &str, panel: &str, app: &str, before: &str) -> bool {
    let mut request = apps.pin_request();
    let scope = if frontend.is_empty() { PinScope::Global } else { PinScope::Frontend };
    set_list(request.get().init_list(), scope, frontend, panel);
    request.get().set_app(app);
    request.get().set_before(before);
    request.send().promise.await.unwrap().get().unwrap().get_result().unwrap().get_ok()
}

async fn unpin(apps: &app_service::Client, frontend: &str, panel: &str, app: &str) -> bool {
    let mut request = apps.unpin_request();
    let scope = if frontend.is_empty() { PinScope::Global } else { PinScope::Frontend };
    set_list(request.get().init_list(), scope, frontend, panel);
    request.get().set_app(app);
    request.send().promise.await.unwrap().get().unwrap().get_result().unwrap().get_ok()
}

#[test]
fn pinned_lists() {
    let file = |root: &Path| root.join("config/maia").join(maia_apps::settings::MAIA_VERSION).join("maia-apps-service.json");
    let saved = |root: &Path| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(file(root)).unwrap()).unwrap() };
    let sandbox = Sandbox::start("pins");
    local(async {
        let apps = sandbox.connect().await;

        // A list never saved starts as the shell's defaults (the first installed of each group),
        // saved at once
        let defaults: &[&[&str]] = &[&["missing.desktop", "editor.desktop"], &["viewer.desktop"], &["browser.desktop"]];
        let (_taskbar, taskbar) = watch_pins(&apps, PinScope::Frontend, "org.maia.lumen", "taskbar", defaults).await.unwrap();
        taskbar.now(&["editor.desktop", "viewer.desktop", "browser.desktop"]).await;
        assert_eq!(saved(&sandbox.root)["pins"]["frontends"]["org.maia.lumen"]["taskbar"], serde_json::json!(["editor.desktop", "viewer.desktop", "browser.desktop"]));

        // Another shell's defaults do not replace a saved list
        let (_other, other) = watch_pins(&apps, PinScope::Frontend, "org.maia.lumen", "taskbar", &[&["browser.desktop"]]).await.unwrap();
        other.now(&["editor.desktop", "viewer.desktop", "browser.desktop"]).await;

        // Another list: its own, empty without defaults, nothing saved for it
        let (_dock, dock) = watch_pins(&apps, PinScope::Global, "", "dock", &[]).await.unwrap();
        dock.now(&[]).await;
        assert!(saved(&sandbox.root)["pins"]["global"].get("dock").is_none());
        // The same panel name in another frontend is another list
        let (_maia, maia) = watch_pins(&apps, PinScope::Frontend, "org.maia.maia", "taskbar", &[]).await.unwrap();
        maia.now(&[]).await;

        // Moving and unpinning: every listener of the list hears it, the others nothing
        let heard_by_dock = dock.lists();
        assert!(pin(&apps, "org.maia.lumen", "taskbar", "browser.desktop", "editor.desktop").await);
        taskbar.now(&["browser.desktop", "editor.desktop", "viewer.desktop"]).await;
        other.now(&["browser.desktop", "editor.desktop", "viewer.desktop"]).await;
        assert!(unpin(&apps, "org.maia.lumen", "taskbar", "viewer.desktop").await);
        taskbar.now(&["browser.desktop", "editor.desktop"]).await;
        assert_eq!(dock.lists(), heard_by_dock);
        assert!(maia.0.borrow().iter().all(|list| list.is_empty()));

        // Only installed applications, valid names
        assert!(!pin(&apps, "org.maia.lumen", "taskbar", "missing.desktop", "").await);
        assert!(!pin(&apps, "org.maia.lumen", "a/b", "editor.desktop", "").await);
        // A frontend may be called "global": its list is its own, not the shared one
        let heard_by_dock = dock.lists();
        assert!(pin(&apps, "global", "dock", "editor.desktop", "").await);
        assert_eq!(saved(&sandbox.root)["pins"]["frontends"]["global"]["dock"], serde_json::json!(["editor.desktop"]));
        assert_eq!(dock.lists(), heard_by_dock);
        assert!(watch_pins(&apps, PinScope::Frontend, "", "taskbar", &[]).await.is_err());

        // Two lists changed at once: both saved (they share the file)
        let (a, b) = futures::join!(
            pin(&apps, "", "dock", "viewer.desktop", ""),
            pin(&apps, "org.maia.maia", "taskbar", "editor.desktop", "")
        );
        assert!(a && b);
        dock.now(&["viewer.desktop"]).await;
        maia.now(&["editor.desktop"]).await;
        let lists = &saved(&sandbox.root)["pins"];
        assert_eq!(lists["global"]["dock"], serde_json::json!(["viewer.desktop"]));
        assert_eq!(lists["frontends"]["org.maia.maia"]["taskbar"], serde_json::json!(["editor.desktop"]));
        assert_eq!(lists["frontends"]["org.maia.lumen"]["taskbar"], serde_json::json!(["browser.desktop", "editor.desktop"]));

        // One file for the service: a favourite and a pin changed at once, neither lost
        let mut favorite = apps.add_favorite_request();
        favorite.get().set_app("viewer.desktop");
        favorite.get().set_before("");
        let (added, pinned) = futures::join!(
            async { favorite.send().promise.await.unwrap().get().unwrap().get_result().unwrap().get_ok() },
            pin(&apps, "", "dock", "editor.desktop", "")
        );
        assert!(added && pinned);
        dock.now(&["viewer.desktop", "editor.desktop"]).await;
        let all = saved(&sandbox.root);
        assert_eq!(all["favorites"], serde_json::json!(["viewer.desktop"]));
        assert_eq!(all["pins"]["global"]["dock"], serde_json::json!(["viewer.desktop", "editor.desktop"]));
        let dir = file(&sandbox.root).parent().unwrap().to_path_buf();
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["maia-apps-service.json"], "the service's settings in its own file only");
    });
}
