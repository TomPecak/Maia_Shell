//! The service as a program: a session with a fake compositor, fake processes (small shell
//! scripts) and the fake logind, driven over its real Cap'n Proto socket.
//!
//! Every fake process writes what happens to it into a log file of the test ("start shell",
//! "stop shell", "env shell WAYLAND_DISPLAY=…"), so the tests check the order of the start and the
//! end, the environment and the restarts from outside, as the session would show them.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use tokio_util::compat::TokioAsyncReadCompatExt;

use maia_session::session_capnp::{self as s, session_listener, session_service};
use maia_session::autostart_capnp::{self as a, autostart, entries_listener};
use maia_session::frontends_capnp::{self as f, frontends_service};

const TIMEOUT: Duration = Duration::from_secs(10);

/// The fake compositor: runs the ready helper with a display of its own, then waits for SIGTERM
const COMPOSITOR: &str = r#"#!/bin/sh
LOG="$1"; READY="$2"
echo "start compositor" >> "$LOG"
trap 'echo "stop compositor" >> "$LOG"; exit 0' TERM
if [ "$NO_READY" != 1 ]; then
    WAYLAND_DISPLAY=wayland-fake-7 DISPLAY=:77 sh -c "$READY"
fi
while :; do sleep 0.05; done
"#;

/// A fake Wayfire: its [autostart] runs maia = "$MAIA_SESSION_SCRIPT" through sh, quoted, without arguments
const COMPOSITOR_AUTOSTART: &str = r#"#!/bin/sh
LOG="$1"
echo "start compositor" >> "$LOG"
trap 'echo "stop compositor" >> "$LOG"; exit 0' TERM
WAYLAND_DISPLAY=wayland-fake-7 DISPLAY=:77 sh -c '"$MAIA_SESSION_SCRIPT"' &
while :; do sleep 0.05; done
"#;

/// A fake process: run (until SIGTERM), crash (exit 3), crash-once (then run), hang (ignores SIGTERM)
const PROCESS: &str = r#"#!/bin/sh
LOG="$1"; NAME="$2"; MODE="$3"
echo "start $NAME $$" >> "$LOG"
echo "env $NAME WAYLAND_DISPLAY=$WAYLAND_DISPLAY DISPLAY=$DISPLAY SOCKET=${MAIA_SESSION_SOCKET:+set} EXTRA=$EXTRA" >> "$LOG"
case "$MODE" in
    crash) exit 3 ;;
    crash-once)
        if [ ! -e "$LOG.$NAME.crashed" ]; then touch "$LOG.$NAME.crashed"; exit 3; fi ;;
    hang) trap '' TERM ;;
esac
[ "$MODE" = hang ] || trap 'echo "stop $NAME" >> "$LOG"; exit 0' TERM
while :; do sleep 0.05; done
"#;

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Setup {
    dir: PathBuf,
    service: Child,
}

impl Setup {
    /// A session with these [[process]] entries ("%P" stands for the fake process script, "%L" for the log)
    fn start(processes: &str, compositor_extra: &str, env: &[(&str, &str)]) -> Setup {
        Setup::start_prepared(processes, compositor_extra, env, |_| Vec::new())
    }

    /// As start; `prepare` fills the test's directory first and gives more variables
    fn start_prepared(
        processes: &str,
        compositor_extra: &str,
        env: &[(&str, &str)],
        prepare: impl FnOnce(&Path) -> Vec<(String, String)>,
    ) -> Setup {
        // Short: AF_UNIX paths are limited to about 108 bytes
        let dir = PathBuf::from(format!("/tmp/mst-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let prepared = prepare(&dir);
        let compositor = dir.join("compositor.sh");
        let process = dir.join("process.sh");
        let autostart = compositor_extra.contains("ready = \"autostart\"");
        std::fs::write(&compositor, if autostart { COMPOSITOR_AUTOSTART } else { COMPOSITOR }).unwrap();
        std::fs::write(&process, PROCESS).unwrap();
        let log = dir.join("log");
        std::fs::write(&log, "").unwrap();
        let manifest = format!(
            "version = 1\n[compositor.fake]\ncommand = [\"sh\", \"{}\", \"{}\"]\n{}\n{}",
            compositor.display(),
            log.display(),
            if autostart { compositor_extra.to_string() } else { format!("ready = \"argument\"\n{compositor_extra}") },
            processes.replace("%P", &process.display().to_string()).replace("%L", &log.display().to_string())
        );
        std::fs::write(dir.join("session.toml"), manifest).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_maia-session-service"));
        command
            .args(["--compositor", "fake"])
            .env("MAIA_SESSION_MANIFEST", dir.join("session.toml"))
            .env("MAIA_SESSION_SOCKET", dir.join("s.sock"))
            // Never the autostart socket of the session this test runs in
            .env("MAIA_AUTOSTART_SOCKET", dir.join("a.sock"))
            .env("MAIA_FRONTENDS_SOCKET", dir.join("f.sock"))
            // Never the user's settings
            .env("MAIA_CONFIG_DIR", dir.join("config"))
            .env("MAIA_SESSION_BACKEND", "fake")
            .env("MAIA_SESSION_TEST", "1")
            .env("MAIA_VERSION", "0.0.test")
            // No session bus: the activation export fails at once, as in a bare test
            .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
            .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
            // The outer display must not reach the children
            .env("WAYLAND_DISPLAY", "wayland-outer")
            .env("DISPLAY", ":0")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(std::fs::File::create(dir.join("service.log")).unwrap());
        for (name, value) in env {
            command.env(name, value);
        }
        for (name, value) in prepared {
            command.env(name, value);
        }
        let service = command.spawn().expect("the service");
        Setup { dir, service }
    }

    fn log(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.join("log")).unwrap_or_default().lines().map(str::to_string).collect()
    }

    fn service_log(&self) -> String {
        std::fs::read_to_string(self.dir.join("service.log")).unwrap_or_default()
    }

    /// The events of the fake processes, without their pids and env lines
    fn events(&self) -> Vec<String> {
        self.log()
            .into_iter()
            .filter(|l| l.starts_with("start ") || l.starts_with("stop "))
            .map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" "))
            .collect()
    }

    fn wait_log(&self, line: &str) {
        let start = Instant::now();
        while !self.log().iter().any(|l| l.starts_with(line)) {
            assert!(start.elapsed() < TIMEOUT, "no \"{line}\" in {:?}\n{}", self.log(), self.service_log());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_exit(&mut self) -> i32 {
        let start = Instant::now();
        loop {
            if let Some(status) = self.service.try_wait().unwrap() {
                return status.code().unwrap_or(-1);
            }
            assert!(start.elapsed() < TIMEOUT, "the service did not end\n{}", self.service_log());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn socket(&self) -> PathBuf {
        self.dir.join("s.sock")
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = self.service.kill();
        let _ = self.service.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn process(name: &str, kind: &str, mode: &str, extra: &str) -> String {
    format!(
        "[[process]]\nname = \"{name}\"\nkind = \"{kind}\"\ncommand = [\"sh\", \"%P\", \"%L\", \"{name}\", \"{mode}\"]\n{extra}\n"
    )
}

// --- A client of the contract ---

#[derive(Clone, Debug, Default)]
struct Heard {
    state: Option<s::State>,
    ending: Option<s::EndAction>,
    children: Vec<(String, s::ChildState, u32)>,
}

struct Listener(Rc<RefCell<Heard>>);

fn child_of(child: s::child::Reader) -> capnp::Result<(String, s::ChildState, u32)> {
    Ok((child.get_name()?.to_string()?, child.get_state()?, child.get_restarts()))
}

impl session_listener::Server for Listener {
    async fn snapshot(
        self: Rc<Self>,
        params: session_listener::SnapshotParams,
        _: session_listener::SnapshotResults,
    ) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let mut heard = self.0.borrow_mut();
        heard.state = Some(params.get_state()?);
        for child in params.get_children()? {
            heard.children.push(child_of(child)?);
        }
        Ok(())
    }

    async fn state_changed(
        self: Rc<Self>,
        params: session_listener::StateChangedParams,
        _: session_listener::StateChangedResults,
    ) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let mut heard = self.0.borrow_mut();
        heard.state = Some(params.get_state()?);
        heard.ending = Some(params.get_ending()?.get_action()?);
        Ok(())
    }

    async fn capabilities_changed(
        self: Rc<Self>,
        _: session_listener::CapabilitiesChangedParams,
        _: session_listener::CapabilitiesChangedResults,
    ) -> Result<(), capnp::Error> {
        Ok(())
    }

    async fn child_changed(
        self: Rc<Self>,
        params: session_listener::ChildChangedParams,
        _: session_listener::ChildChangedResults,
    ) -> Result<(), capnp::Error> {
        let child = child_of(params.get()?.get_child()?)?;
        let mut heard = self.0.borrow_mut();
        match heard.children.iter_mut().find(|c| c.0 == child.0) {
            Some(existing) => *existing = child,
            None => heard.children.push(child),
        }
        Ok(())
    }
}

struct Client {
    service: session_service::Client,
    heard: Rc<RefCell<Heard>>,
    _subscription: s::subscription::Client,
}

async fn connect(socket: &Path) -> Client {
    let start = Instant::now();
    let stream = loop {
        match tokio::net::UnixStream::connect(socket).await {
            Ok(stream) => break stream,
            Err(_) if start.elapsed() < TIMEOUT => tokio::time::sleep(Duration::from_millis(20)).await,
            Err(error) => panic!("{}: {error}", socket.display()),
        }
    };
    let (reader, writer) = stream.compat().split();
    let network = Box::new(twoparty::VatNetwork::new(
        futures::io::BufReader::new(reader),
        futures::io::BufWriter::new(writer),
        rpc_twoparty_capnp::Side::Client,
        Default::default(),
    ));
    let mut rpc_system = RpcSystem::new(network, None);
    let service: session_service::Client = rpc_system.bootstrap(rpc_twoparty_capnp::Side::Server);
    tokio::task::spawn_local(async move {
        let _ = rpc_system.await;
    });
    let heard = Rc::new(RefCell::new(Heard::default()));
    let mut request = service.watch_request();
    request.get().set_listener(capnp_rpc::new_client(Listener(heard.clone())));
    let subscription = request.send().promise.await.unwrap().get().unwrap().get_subscription().unwrap();
    Client { service, heard, _subscription: subscription }
}

impl Client {
    async fn wait<F: Fn(&Heard) -> bool>(&self, what: &str, condition: F) {
        let start = Instant::now();
        while !condition(&self.heard.borrow()) {
            assert!(start.elapsed() < TIMEOUT, "waiting for {what}: {:?}", self.heard.borrow());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn running(&self) {
        self.wait("running", |h| h.state == Some(s::State::Running)).await;
    }

    async fn control(&self) -> s::session_control::Client {
        self.service.control_request().send().promise.await.unwrap().get().unwrap().get_control().unwrap()
    }

    async fn logout(&self) -> s::ErrorCode {
        let control = self.control().await;
        let reply = control.logout_request().send().promise.await.unwrap();
        reply.get().unwrap().get_result().unwrap().get_error().unwrap()
    }

    async fn power_off(&self) -> s::ErrorCode {
        let control = self.control().await;
        let reply = control.power_off_request().send().promise.await.unwrap();
        reply.get().unwrap().get_result().unwrap().get_error().unwrap()
    }

    fn child(&self, name: &str) -> Option<(s::ChildState, u32)> {
        self.heard.borrow().children.iter().find(|c| c.0 == name).map(|c| (c.1, c.2))
    }
}

fn local<F: std::future::Future>(future: F) -> F::Output {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    tokio::task::LocalSet::new().block_on(&runtime, future)
}

// --- The tests ---

#[test]
fn starts_in_order_and_logs_out_in_reverse() {
    let processes = [
        process("helper", "helper", "run", ""),
        process("service", "maia-service", "run", "restart = \"always\"\nenvironment = { EXTRA = \"x\" }"),
        process("shell", "shell", "run", "restart = \"always\""),
    ]
    .concat();
    let mut setup = Setup::start(&processes, "", &[]);
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;
        setup.wait_log("start shell");
        assert_eq!(setup.events(), ["start compositor", "start helper", "start service", "start shell"]);
        // The display of the compositor, never the outer one; the session socket; the process's own variables
        let env: Vec<String> = setup.log().into_iter().filter(|l| l.starts_with("env ")).collect();
        for line in &env {
            assert!(line.contains("WAYLAND_DISPLAY=wayland-fake-7 DISPLAY=:77 SOCKET=set"), "{line}");
        }
        assert!(env.iter().any(|l| l.starts_with("env service") && l.ends_with("EXTRA=x")), "{env:?}");

        assert_eq!(client.logout().await, s::ErrorCode::None);
        client.wait("ending", |h| h.state == Some(s::State::Ending)).await;
    });
    assert_eq!(setup.wait_exit(), 0);
    let events = setup.events();
    let stop = |name: &str| events.iter().position(|e| *e == format!("stop {name}")).unwrap_or_else(|| panic!("{events:?}"));
    // The shell first, the compositor last
    assert!(stop("shell") < stop("service") && stop("shell") < stop("helper"), "{events:?}");
    assert_eq!(events.last().map(String::as_str), Some("stop compositor"), "{events:?}");
}

#[test]
fn a_crashed_service_comes_back() {
    let processes = [
        process("service", "maia-service", "crash-once", "restart = \"always\""),
        process("shell", "shell", "run", "restart = \"always\""),
    ]
    .concat();
    let setup = Setup::start(&processes, "", &[]);
    local(async {
        let client = connect(&setup.socket()).await;
        client
            .wait("the service restarted", |h| {
                h.children.iter().any(|c| c.0 == "service" && c.1 == s::ChildState::Running && c.2 == 1)
            })
            .await;
        assert_eq!(setup.events().iter().filter(|e| *e == "start service").count(), 2);
        assert_eq!(client.child("shell").map(|c| c.0), Some(s::ChildState::Running));
    });
}

#[test]
fn a_shell_that_keeps_crashing_ends_the_session() {
    let processes = [
        process("service", "maia-service", "run", "restart = \"always\""),
        process("shell", "shell", "crash", "restart = \"always\"\ngive_up = { crashes = 2, within = 60, then = \"end-session\" }"),
    ]
    .concat();
    let mut setup = Setup::start(&processes, "", &[]);
    assert_eq!(setup.wait_exit(), 1);
    let events = setup.events();
    assert_eq!(events.iter().filter(|e| *e == "start shell").count(), 2, "{events:?}");
    assert!(events.contains(&"stop service".to_string()) && events.contains(&"stop compositor".to_string()), "{events:?}");
}

#[test]
fn power_off_ends_the_session_after_logind_accepted() {
    let mut setup = Setup::start(&process("shell", "shell", "run", "restart = \"always\""), "", &[]);
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;
        assert_eq!(client.power_off().await, s::ErrorCode::None);
        client.wait("ending", |h| h.ending == Some(s::EndAction::PowerOff)).await;
    });
    assert_eq!(setup.wait_exit(), 0);
    assert!(setup.service_log().contains("fake logind: PowerOff"), "{}", setup.service_log());
}

#[test]
fn a_refused_power_off_leaves_the_session_running() {
    let setup = Setup::start(&process("shell", "shell", "run", "restart = \"always\""), "", &[("MAIA_SESSION_FAKE_LOGIND", "deny")]);
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;
        assert_eq!(client.power_off().await, s::ErrorCode::NotAllowed);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(client.heard.borrow().state, Some(s::State::Running));
        // The next request is not blocked by the refused one
        assert_eq!(client.power_off().await, s::ErrorCode::NotAllowed);
    });
    assert!(!setup.events().contains(&"stop shell".to_string()));
}

#[test]
fn a_compositor_that_never_reports_ends_the_session() {
    let mut setup = Setup::start(&process("shell", "shell", "run", ""), "ready_timeout = 1", &[("NO_READY", "1")]);
    let started = Instant::now();
    assert_eq!(setup.wait_exit(), 1);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!setup.events().contains(&"start shell".to_string()));
    assert!(setup.service_log().contains("did not report its display"), "{}", setup.service_log());
}

#[test]
fn a_hanging_process_does_not_hold_up_the_logout() {
    let processes = [
        process("stubborn", "maia-service", "hang", "stop_timeout = 1"),
        process("shell", "shell", "run", ""),
    ]
    .concat();
    let mut setup = Setup::start(&processes, "", &[]);
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;
        assert_eq!(client.logout().await, s::ErrorCode::None);
    });
    let started = Instant::now();
    assert_eq!(setup.wait_exit(), 0);
    assert!(started.elapsed() < Duration::from_secs(6), "{:?}", started.elapsed());
    assert!(setup.service_log().contains("stubborn did not end within 1 s"), "{}", setup.service_log());
}

#[test]
fn sigterm_ends_the_session_in_order() {
    let mut setup = Setup::start(&process("shell", "shell", "run", ""), "", &[]);
    local(async {
        connect(&setup.socket()).await.running().await;
    });
    // SAFETY: kill with plain values
    unsafe { libc::kill(setup.service.id() as i32, libc::SIGTERM) };
    assert_eq!(setup.wait_exit(), 0);
    assert_eq!(setup.events(), ["start compositor", "start shell", "stop shell", "stop compositor"]);
}

#[test]
fn nothing_outlives_a_killed_service() {
    let mut setup = Setup::start(&process("shell", "shell", "run", ""), "", &[]);
    local(async {
        connect(&setup.socket()).await.running().await;
    });
    setup.wait_log("start shell");
    let pid: i32 = setup.log().iter().find(|l| l.starts_with("start shell")).unwrap().split(' ').nth(2).unwrap().parse().unwrap();
    setup.service.kill().unwrap();
    setup.wait_exit();
    let start = Instant::now();
    // SAFETY: kill with signal 0 only checks whether the process is there
    while unsafe { libc::kill(pid, 0) } == 0 {
        assert!(start.elapsed() < TIMEOUT, "the shell (pid {pid}) outlived the service");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_compositor_with_autostart_runs_the_helper_without_arguments() {
    let setup = Setup::start(&process("shell", "shell", "run", ""), "ready = \"autostart\"", &[]);
    local(async {
        connect(&setup.socket()).await.running().await;
    });
    setup.wait_log("start shell");
    let env: Vec<String> = setup.log().into_iter().filter(|l| l.starts_with("env shell")).collect();
    assert!(env[0].contains("WAYLAND_DISPLAY=wayland-fake-7"), "{env:?}");
}

// --- Applications ---

#[derive(Default)]
struct AppsHeard {
    snapshot: bool,
    running: Vec<(u64, String, u32)>,
    ended: Vec<(u64, String)>,
}

struct AppsListener(Rc<RefCell<AppsHeard>>);

impl s::apps_listener::Server for AppsListener {
    async fn snapshot(self: Rc<Self>, params: s::apps_listener::SnapshotParams, _: s::apps_listener::SnapshotResults) -> Result<(), capnp::Error> {
        let mut heard = self.0.borrow_mut();
        for app in params.get()?.get_apps()? {
            heard.running.push((app.get_instance(), app.get_app_id()?.to_string()?, app.get_pid()));
        }
        heard.snapshot = true;
        Ok(())
    }
    async fn started(self: Rc<Self>, params: s::apps_listener::StartedParams, _: s::apps_listener::StartedResults) -> Result<(), capnp::Error> {
        let app = params.get()?.get_app()?;
        self.0.borrow_mut().running.push((app.get_instance(), app.get_app_id()?.to_string()?, app.get_pid()));
        Ok(())
    }
    async fn ended(self: Rc<Self>, params: s::apps_listener::EndedParams, _: s::apps_listener::EndedResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let mut heard = self.0.borrow_mut();
        let instance = params.get_instance();
        heard.running.retain(|a| a.0 != instance);
        heard.ended.push((instance, params.get_exit()?.to_string()?));
        Ok(())
    }
}

/// Starts `sh -c <script>` as the application `id`; (error, instance, pid)
async fn start_app(client: &Client, id: &str, script: &str, token: &str) -> (s::ErrorCode, u64, u32) {
    let mut request = client.service.start_app_request();
    request.get().set_app_id(id);
    {
        let mut command = request.get().init_command(3);
        command.set(0, "sh");
        command.set(1, "-c");
        command.set(2, script);
    }
    if !token.is_empty() {
        let mut variable = request.get().init_environment(1).get(0);
        variable.set_name("XDG_ACTIVATION_TOKEN");
        variable.set_value(token);
    }
    request.get().set_working_directory("/tmp");
    let reply = request.send().promise.await.unwrap();
    let r = reply.get().unwrap();
    let app = r.get_app().unwrap();
    (r.get_result().unwrap().get_error().unwrap(), app.get_instance(), app.get_pid())
}

#[test]
fn applications_run_in_the_session_and_end_before_it() {
    let processes = [process("shell", "shell", "run", "restart = \"always\"")].concat();
    let mut setup = Setup::start(&processes, "", &[]);
    let log = setup.dir.join("log");
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;
        let heard = Rc::new(RefCell::new(AppsHeard::default()));
        let mut request = client.service.watch_apps_request();
        request.get().set_listener(capnp_rpc::new_client(AppsListener(heard.clone())));
        let _subscription = request.send().promise.await.unwrap();

        // The session's display, the token of this start, the working directory
        let script = format!(
            "echo \"app $WAYLAND_DISPLAY $XDG_ACTIVATION_TOKEN $(pwd)\" >> {log}; trap 'echo \"stop app\" >> {log}; exit 0' TERM; \
             while :; do sleep 0.05; done",
            log = log.display()
        );
        let (error, instance, pid) = start_app(&client, "org.example.editor.desktop", &script, "tok-1").await;
        assert_eq!(error, s::ErrorCode::None);
        assert!(instance > 0 && pid > 0);
        setup.wait_log("app ");
        assert!(setup.log().contains(&"app wayland-fake-7 tok-1 /tmp".to_string()), "{:?}", setup.log());
        let start = Instant::now();
        while heard.borrow().running.is_empty() {
            assert!(start.elapsed() < TIMEOUT);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(heard.borrow().running[0], (instance, "org.example.editor.desktop".to_string(), pid));

        // In a session of its own, with no controlling terminal: in this service's terminal
        // session a process group in the background is stopped when it touches the terminal
        // (Claude Desktop was, half started). /proc/<pid>/stat: pid comm state ppid pgrp session tty_nr
        let ids = setup.dir.join("ids");
        let script = format!("set -- $(cat /proc/$$/stat); echo \"$1 $5 $6 $7\" > {}", ids.display());
        let (error, _, pid) = start_app(&client, "org.example.ids.desktop", &script, "").await;
        assert_eq!(error, s::ErrorCode::None);
        let start = Instant::now();
        while std::fs::read_to_string(&ids).map(|t| t.trim().split(' ').count() < 4).unwrap_or(true) {
            assert!(start.elapsed() < TIMEOUT, "the application did not write its ids");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let written = std::fs::read_to_string(&ids).unwrap();
        let ids: Vec<&str> = written.trim().split(' ').collect();
        let own = pid.to_string();
        assert_eq!(ids, [own.as_str(), own.as_str(), own.as_str(), "0"], "pid, process group, session, terminal");

        // One that ends at once (it handed its files to one already running)
        let (_, quick, _) = start_app(&client, "org.example.quick.desktop", "exit 0", "").await;
        let start = Instant::now();
        while !heard.borrow().ended.iter().any(|(i, _)| *i == quick) {
            assert!(start.elapsed() < TIMEOUT, "the quick one did not end");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(heard.borrow().ended.contains(&(quick, "exit code 0".to_string())), "{:?}", heard.borrow().ended);

        // Not installed
        let mut request = client.service.start_app_request();
        request.get().set_app_id("x.desktop");
        request.get().init_command(1).set(0, "no-such-program-maia");
        let reply = request.send().promise.await.unwrap();
        assert_eq!(reply.get().unwrap().get_result().unwrap().get_error().unwrap(), s::ErrorCode::NotFound);

        assert_eq!(client.logout().await, s::ErrorCode::None);
    });
    assert_eq!(setup.wait_exit(), 0);
    let events = setup.events();
    let at = |e: &str| events.iter().position(|x| x == e).unwrap_or_else(|| panic!("{events:?}"));
    // The application first, while the shell and the compositor still run
    assert!(at("stop app") < at("stop shell") && at("stop shell") < at("stop compositor"), "{events:?}");
}

// --- The autostart ---

/// What an autostart listener heard last: (id, origin, enabled, applies here) by name
#[derive(Default)]
struct AutostartHeard {
    lists: u32,
    entries: Vec<(String, a::Origin, bool, bool)>,
}

struct AutostartListener(Rc<RefCell<AutostartHeard>>);

impl entries_listener::Server for AutostartListener {
    async fn entries(self: Rc<Self>, params: entries_listener::EntriesParams, _: entries_listener::EntriesResults) -> Result<(), capnp::Error> {
        let mut entries = Vec::new();
        for entry in params.get()?.get_entries()? {
            entries.push((entry.get_id()?.to_string()?, entry.get_origin()?, entry.get_enabled(), entry.get_applies_here()));
        }
        let mut heard = self.0.borrow_mut();
        heard.lists += 1;
        heard.entries = entries;
        Ok(())
    }
}

async fn connect_autostart(socket: &Path) -> autostart::Client {
    let start = Instant::now();
    let stream = loop {
        match tokio::net::UnixStream::connect(socket).await {
            Ok(stream) => break stream,
            Err(_) if start.elapsed() < TIMEOUT => tokio::time::sleep(Duration::from_millis(20)).await,
            Err(error) => panic!("{}: {error}", socket.display()),
        }
    };
    let (reader, writer) = stream.compat().split();
    let network = Box::new(twoparty::VatNetwork::new(
        futures::io::BufReader::new(reader),
        futures::io::BufWriter::new(writer),
        rpc_twoparty_capnp::Side::Client,
        Default::default(),
    ));
    let mut rpc_system = RpcSystem::new(network, None);
    let service: autostart::Client = rpc_system.bootstrap(rpc_twoparty_capnp::Side::Server);
    tokio::task::spawn_local(async move {
        let _ = rpc_system.await;
    });
    service
}

async fn wait_heard<F: Fn(&AutostartHeard) -> bool>(heard: &Rc<RefCell<AutostartHeard>>, what: &str, condition: F) {
    let start = Instant::now();
    while !condition(&heard.borrow()) {
        assert!(start.elapsed() < TIMEOUT, "waiting for {what}: {:?}", heard.borrow().entries);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn entry_of(heard: &AutostartHeard, id: &str) -> Option<(a::Origin, bool, bool)> {
    heard.entries.iter().find(|e| e.0 == id).map(|e| (e.1, e.2, e.3))
}

async fn set_enabled(client: &autostart::Client, id: &str, enabled: bool) -> a::ErrorCode {
    let mut request = client.set_enabled_request();
    request.get().set_id(id);
    request.get().set_enabled(enabled);
    let reply = request.send().promise.await.unwrap();
    reply.get().unwrap().get_result().unwrap().get_error().unwrap()
}

async fn remove(client: &autostart::Client, id: &str) -> a::ErrorCode {
    let mut request = client.remove_request();
    request.get().set_id(id);
    let reply = request.send().promise.await.unwrap();
    reply.get().unwrap().get_result().unwrap().get_error().unwrap()
}

/// An entry that writes "auto <name>" into the log; `run`: stays until SIGTERM ("stop <name>")
fn autostart_entry(name: &str, log: &Path, run: bool, extra: &str) -> String {
    let script = if run {
        format!("echo auto {name} >> {log}; trap 'echo stop {name} >> {log}; exit 0' TERM; while :; do sleep 0.05; done", log = log.display())
    } else {
        format!("echo auto {name} >> {log}", log = log.display())
    };
    format!("[Desktop Entry]\nType=Application\nName={name}\nExec=sh -c \"{script}\"\n{extra}")
}

#[test]
fn autostart_entries_start_at_login_and_change_over_the_socket() {
    let processes = [process("shell", "shell", "run", "restart = \"always\"")].concat();
    let mut setup = Setup::start_prepared(&processes, "", &[("MAIA_SESSION_AUTOSTART", "1"), ("XDG_CURRENT_DESKTOP", "Maia")], |dir| {
        let log = dir.join("log");
        let (user, system, data) = (dir.join("config/autostart"), dir.join("xdg/autostart"), dir.join("share/applications"));
        for d in [&user, &system, &data] {
            std::fs::create_dir_all(d).unwrap();
        }
        let write = |path: PathBuf, text: String| std::fs::write(path, text).unwrap();
        write(system.join("sys.desktop"), autostart_entry("sys", &log, false, ""));
        write(system.join("gnome.desktop"), autostart_entry("gnome", &log, false, "OnlyShowIn=GNOME;\n"));
        write(system.join("off.desktop"), autostart_entry("off", &log, false, "X-GNOME-Autostart-enabled=false\n"));
        write(system.join("hidden.desktop"), autostart_entry("hidden", &log, false, ""));
        write(user.join("hidden.desktop"), "[Desktop Entry]\nHidden=true\n".into());
        write(system.join("later.desktop"), autostart_entry("later", &log, false, "X-GNOME-Autostart-Delay=1\n"));
        write(user.join("mine.desktop"), autostart_entry("mine", &log, true, ""));
        write(data.join("org.example.app.desktop"), autostart_entry("app", &log, false, ""));
        let path = |p: &Path| p.display().to_string();
        vec![
            ("XDG_CONFIG_HOME".into(), path(&dir.join("config"))),
            ("XDG_CONFIG_DIRS".into(), path(&dir.join("xdg"))),
            ("XDG_DATA_HOME".into(), path(&dir.join("share"))),
            ("XDG_DATA_DIRS".into(), path(&dir.join("nothing"))),
        ]
    });
    let user = setup.dir.join("config/autostart");
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;

        // At login: the ones that apply here, the delayed one a second later
        setup.wait_log("auto sys");
        setup.wait_log("auto mine");
        setup.wait_log("auto later");
        let log = setup.log();
        for never in ["auto gnome", "auto off", "auto hidden", "auto app"] {
            assert!(!log.iter().any(|l| l == never), "{never} in {log:?}");
        }

        // The list, sorted by name
        let service = connect_autostart(&setup.dir.join("a.sock")).await;
        let heard = Rc::new(RefCell::new(AutostartHeard::default()));
        let mut request = service.watch_request();
        request.get().set_listener(capnp_rpc::new_client(AutostartListener(heard.clone())));
        let _subscription = request.send().promise.await.unwrap();
        wait_heard(&heard, "the list", |h| h.lists > 0).await;
        {
            let h = heard.borrow();
            let ids: Vec<&str> = h.entries.iter().map(|e| e.0.as_str()).collect();
            assert_eq!(ids, ["gnome.desktop", "hidden.desktop", "later.desktop", "mine.desktop", "off.desktop", "sys.desktop"]);
            assert_eq!(entry_of(&h, "sys.desktop"), Some((a::Origin::System, true, true)));
            assert_eq!(entry_of(&h, "gnome.desktop"), Some((a::Origin::System, true, false)));
            assert_eq!(entry_of(&h, "off.desktop"), Some((a::Origin::System, false, true)));
            assert_eq!(entry_of(&h, "hidden.desktop"), Some((a::Origin::Changed, false, true)));
            assert_eq!(entry_of(&h, "mine.desktop"), Some((a::Origin::User, true, true)));
        }

        // A system entry turned off: a copy of the user's, Hidden; on again
        assert_eq!(set_enabled(&service, "sys.desktop", false).await, a::ErrorCode::None);
        wait_heard(&heard, "sys off", |h| entry_of(h, "sys.desktop") == Some((a::Origin::Changed, false, true))).await;
        assert!(std::fs::read_to_string(user.join("sys.desktop")).unwrap().contains("Hidden=true"));
        assert_eq!(set_enabled(&service, "sys.desktop", true).await, a::ErrorCode::None);
        wait_heard(&heard, "sys on", |h| entry_of(h, "sys.desktop").is_some_and(|e| e.1)).await;
        // Hidden only by the user: on again is the system's entry as it is
        assert_eq!(set_enabled(&service, "hidden.desktop", true).await, a::ErrorCode::None);
        wait_heard(&heard, "hidden on", |h| entry_of(h, "hidden.desktop") == Some((a::Origin::System, true, true))).await;
        assert!(!user.join("hidden.desktop").exists());
        // Turned off by its X-GNOME key: on
        assert_eq!(set_enabled(&service, "off.desktop", true).await, a::ErrorCode::None);
        wait_heard(&heard, "off on", |h| entry_of(h, "off.desktop") == Some((a::Origin::Changed, true, true))).await;
        assert_eq!(set_enabled(&service, "nothing.desktop", true).await, a::ErrorCode::NotFound);

        // An application added, then removed; a system entry can only be turned off
        let mut request = service.add_application_request();
        request.get().set_application("org.example.app.desktop");
        let reply = request.send().promise.await.unwrap();
        assert_eq!(reply.get().unwrap().get_result().unwrap().get_error().unwrap(), a::ErrorCode::None);
        assert_eq!(reply.get().unwrap().get_id().unwrap().to_str().unwrap(), "org.example.app.desktop");
        wait_heard(&heard, "the application", |h| entry_of(h, "org.example.app.desktop") == Some((a::Origin::User, true, true))).await;
        let mut request = service.add_application_request();
        request.get().set_application("org.example.missing.desktop");
        let reply = request.send().promise.await.unwrap();
        assert_eq!(reply.get().unwrap().get_result().unwrap().get_error().unwrap(), a::ErrorCode::NotFound);
        assert_eq!(remove(&service, "org.example.app.desktop").await, a::ErrorCode::None);
        wait_heard(&heard, "the application gone", |h| entry_of(h, "org.example.app.desktop").is_none()).await;
        assert_eq!(remove(&service, "sys.desktop").await, a::ErrorCode::NotAllowed);

        // Written by another program: seen through inotify
        std::fs::write(user.join("outside.desktop"), autostart_entry("outside", &setup.dir.join("log"), false, "")).unwrap();
        wait_heard(&heard, "the outside entry", |h| entry_of(h, "outside.desktop") == Some((a::Origin::User, true, true))).await;
        std::fs::remove_file(user.join("outside.desktop")).unwrap();
        wait_heard(&heard, "the outside entry gone", |h| entry_of(h, "outside.desktop").is_none()).await;

        assert_eq!(client.logout().await, s::ErrorCode::None);
    });
    assert_eq!(setup.wait_exit(), 0);
    let events = setup.events();
    let at = |e: &str| events.iter().position(|x| x == e).unwrap_or_else(|| panic!("{events:?}"));
    // An autostart entry is an application of the session: it ends before the shell
    assert!(at("stop mine") < at("stop shell"), "{events:?}");
    // Changes apply from the next login: nothing more started
    assert!(!setup.log().iter().any(|l| l == "auto app" || l == "auto outside"), "{:?}", setup.log());
}

#[test]
fn a_test_session_runs_no_autostart() {
    let processes = [process("shell", "shell", "run", "")].concat();
    let setup = Setup::start_prepared(&processes, "", &[], |dir| {
        let user = dir.join("config/autostart");
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(user.join("mine.desktop"), autostart_entry("mine", &dir.join("log"), false, "")).unwrap();
        // The system's autostart directory is not there yet
        std::fs::create_dir_all(dir.join("xdg")).unwrap();
        vec![("XDG_CONFIG_HOME".into(), dir.join("config").display().to_string()), ("XDG_CONFIG_DIRS".into(), dir.join("xdg").display().to_string())]
    });
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;
        // Its socket still answers: the settings can be changed
        let service = connect_autostart(&setup.dir.join("a.sock")).await;
        let heard = Rc::new(RefCell::new(AutostartHeard::default()));
        let mut request = service.watch_request();
        request.get().set_listener(capnp_rpc::new_client(AutostartListener(heard.clone())));
        let _subscription = request.send().promise.await.unwrap();
        wait_heard(&heard, "the list", |h| h.entries.len() == 1).await;
        // A directory made later is followed through its parent
        let system = setup.dir.join("xdg/autostart");
        std::fs::create_dir(&system).unwrap();
        std::fs::write(system.join("late.desktop"), autostart_entry("late", &setup.dir.join("log"), false, "")).unwrap();
        wait_heard(&heard, "the late entry", |h| entry_of(h, "late.desktop").is_some()).await;
        std::fs::write(system.join("later.desktop"), autostart_entry("later", &setup.dir.join("log"), false, "")).unwrap();
        wait_heard(&heard, "the later entry", |h| entry_of(h, "later.desktop").is_some()).await;
    });
    assert!(!setup.log().iter().any(|l| l == "auto mine"), "{:?}", setup.log());
}

/// A private bus standing in for the system and session buses: nothing reaches the machine's
#[test]
fn a_session_with_logind_ends_cleanly() {
    let dir = PathBuf::from(format!("/tmp/msb-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let address = format!("unix:path={}/bus", dir.display());
    let mut bus = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--nopidfile", &format!("--address={address}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("dbus-daemon");
    let start = Instant::now();
    while !dir.join("bus").exists() {
        assert!(start.elapsed() < TIMEOUT, "no private bus");
        std::thread::sleep(Duration::from_millis(20));
    }
    let processes = [process("shell", "shell", "run", "restart = \"always\"")].concat();
    // The real backend: it watches logind's signals over D-Bus for the whole session
    let mut setup = Setup::start(&processes, "", &[
        ("MAIA_SESSION_BACKEND", "logind"),
        ("DBUS_SYSTEM_BUS_ADDRESS", &address),
        ("DBUS_SESSION_BUS_ADDRESS", &address),
    ]);
    local(async {
        let client = connect(&setup.socket()).await;
        client.running().await;
        assert_eq!(client.logout().await, s::ErrorCode::None);
    });
    let code = setup.wait_exit();
    let _ = bus.kill();
    let _ = bus.wait();
    let _ = std::fs::remove_dir_all(&dir);
    // The D-Bus connection goes with the session, not in a panic after it
    assert!(!setup.service_log().contains("panicked"), "{}", setup.service_log());
    assert_eq!(code, 0, "{}", setup.service_log());
}

// --- Frontends ---

/// A fake shell: says which frontend it runs, runs until SIGTERM; the frontend "org.maia.crash"
/// ends at once
const SHELL: &str = r#"#!/bin/sh
LOG="$1"
echo "shell $$ $MAIA_FRONTEND $MAIA_FRONTEND_ENTRY" >> "$LOG"
[ "$MAIA_FRONTEND" = org.maia.crash ] && exit 3
trap 'echo "shell-stop $$ $MAIA_FRONTEND" >> "$LOG"; exit 0' TERM
while :; do sleep 0.05; done
"#;

/// Frontends in <dir>/frontends: each a directory with its metadata.json and shell
fn install_frontends(dir: &Path, frontends: &[(&str, &str)]) {
    for (id, name) in frontends {
        let path = dir.join("frontends").join(name);
        std::fs::create_dir_all(path.join("shell")).unwrap();
        std::fs::write(path.join("shell/Main.qml"), "import QtQuick\nItem {}\n").unwrap();
        std::fs::write(
            path.join("metadata.json"),
            format!(r#"{{ "KPlugin": {{ "Id": "{id}", "Name": "{name}", "FormFactors": ["desktop"] }}, "X-Maia-Entry": "shell/Main.qml" }}"#),
        )
        .unwrap();
    }
}

fn frontends_session(chosen: Option<&str>) -> Setup {
    let processes = "[frontends]\ndirectories = [\"%D/frontends\"]\ndefault = \"org.maia.a\"\nswitch_timeout = 2\n\
                     [[process]]\nname = \"shell\"\nkind = \"shell\"\ncommand = [\"sh\", \"%D/shell.sh\", \"%L\"]\nrestart = \"always\"\n";
    let chosen = chosen.map(str::to_string);
    let mut setup = Setup::start_prepared("", "", &[], |dir| {
        install_frontends(dir, &[("org.maia.a", "Alpha"), ("org.maia.b", "Beta"), ("org.maia.crash", "Crash")]);
        std::fs::write(dir.join("shell.sh"), SHELL).unwrap();
        if let Some(chosen) = chosen {
            std::fs::create_dir_all(dir.join("config")).unwrap();
            std::fs::write(dir.join("config/maia-session-service.json"), format!(r#"{{ "frontend": "{chosen}" }}"#)).unwrap();
        }
        Vec::new()
    });
    // The manifest again, with the frontends (the paths are the test's)
    let _ = setup.service.kill();
    let _ = setup.service.wait();
    let manifest = std::fs::read_to_string(setup.dir.join("session.toml")).unwrap()
        + &processes.replace("%D", &setup.dir.display().to_string()).replace("%L", &setup.dir.join("log").display().to_string());
    std::fs::write(setup.dir.join("session.toml"), manifest).unwrap();
    std::fs::write(setup.dir.join("log"), "").unwrap();
    setup.service = restart_service(&setup.dir);
    setup
}

/// The service of a test's directory started again (the same environment as Setup's)
fn restart_service(dir: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_maia-session-service"))
        .args(["--compositor", "fake"])
        .env("MAIA_SESSION_MANIFEST", dir.join("session.toml"))
        .env("MAIA_SESSION_SOCKET", dir.join("s.sock"))
        .env("MAIA_AUTOSTART_SOCKET", dir.join("a.sock"))
        .env("MAIA_FRONTENDS_SOCKET", dir.join("f.sock"))
        .env("MAIA_CONFIG_DIR", dir.join("config"))
        .env("MAIA_SESSION_BACKEND", "fake")
        .env("MAIA_SESSION_TEST", "1")
        .env("MAIA_VERSION", "0.0.test")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("WAYLAND_DISPLAY", "wayland-outer")
        .env("DISPLAY", ":0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(std::fs::OpenOptions::new().create(true).append(true).open(dir.join("service.log")).unwrap())
        .spawn()
        .expect("the service")
}

#[derive(Clone, Debug, Default)]
struct FrontendsHeard {
    ids: Vec<String>,
    active: String,
    pending: String,
    phase: Option<f::Phase>,
}

struct FrontendsListener(Rc<RefCell<FrontendsHeard>>);

impl f::listener::Server for FrontendsListener {
    async fn changed(self: Rc<Self>, params: f::listener::ChangedParams, _: f::listener::ChangedResults) -> Result<(), capnp::Error> {
        let state = params.get()?.get_state()?;
        let mut heard = self.0.borrow_mut();
        heard.ids = state.get_frontends()?.iter().map(|f| Ok(f.get_id()?.to_string()?)).collect::<capnp::Result<_>>()?;
        heard.active = state.get_active()?.to_string()?;
        heard.pending = state.get_pending()?.to_string()?;
        heard.phase = Some(state.get_phase()?);
        Ok(())
    }
}

struct FrontendsClient {
    service: frontends_service::Client,
    heard: Rc<RefCell<FrontendsHeard>>,
    _subscription: f::subscription::Client,
}

async fn connect_frontends(socket: &Path) -> FrontendsClient {
    let start = Instant::now();
    let stream = loop {
        match tokio::net::UnixStream::connect(socket).await {
            Ok(stream) => break stream,
            Err(_) if start.elapsed() < TIMEOUT => tokio::time::sleep(Duration::from_millis(20)).await,
            Err(error) => panic!("{}: {error}", socket.display()),
        }
    };
    let (reader, writer) = stream.compat().split();
    let network = Box::new(twoparty::VatNetwork::new(
        futures::io::BufReader::new(reader),
        futures::io::BufWriter::new(writer),
        rpc_twoparty_capnp::Side::Client,
        Default::default(),
    ));
    let mut rpc_system = RpcSystem::new(network, None);
    let service: frontends_service::Client = rpc_system.bootstrap(rpc_twoparty_capnp::Side::Server);
    tokio::task::spawn_local(async move {
        let _ = rpc_system.await;
    });
    let heard = Rc::new(RefCell::new(FrontendsHeard::default()));
    let mut request = service.watch_request();
    request.get().set_listener(capnp_rpc::new_client(FrontendsListener(heard.clone())));
    let subscription = request.send().promise.await.unwrap().get().unwrap().get_subscription().unwrap();
    FrontendsClient { service, heard, _subscription: subscription }
}

impl FrontendsClient {
    async fn wait<F: Fn(&FrontendsHeard) -> bool>(&self, what: &str, condition: F) {
        let start = Instant::now();
        while !condition(&self.heard.borrow()) {
            assert!(start.elapsed() < TIMEOUT, "waiting for {what}: {:?}", self.heard.borrow());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// switchTo, answered when the switch has ended
    fn switch_to(&self, id: &str) -> impl std::future::Future<Output = f::ErrorCode> + 'static {
        let mut request = self.service.switch_to_request();
        request.get().set_id(id);
        async move { request.send().promise.await.unwrap().get().unwrap().get_result().unwrap().get_error().unwrap() }
    }

    async fn shown(&self, frontend: &str, pid: u32) {
        let mut request = self.service.shown_request();
        request.get().set_frontend(frontend);
        request.get().set_pid(pid);
        request.send().promise.await.unwrap();
    }
}

impl Setup {
    /// The pid of the fake shell that runs `frontend` (the last one started for it)
    fn shell_of(&self, frontend: &str) -> Option<u32> {
        self.log()
            .iter()
            .rev()
            .filter_map(|l| l.strip_prefix("shell "))
            .find(|l| l.split(' ').nth(1) == Some(frontend))
            .and_then(|l| l.split(' ').next()?.parse().ok())
    }

    async fn wait_shell(&self, frontend: &str, not: Option<u32>) -> u32 {
        let start = Instant::now();
        loop {
            if let Some(pid) = self.shell_of(frontend).filter(|pid| Some(*pid) != not) {
                return pid;
            }
            assert!(start.elapsed() < TIMEOUT, "no shell of {frontend} in {:?}\n{}", self.log(), self.service_log());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn chosen(&self) -> String {
        std::fs::read_to_string(self.dir.join("config/maia-session-service.json")).unwrap_or_default()
    }
}

fn alive(pid: u32) -> bool {
    // Through /proc, without unsafe code; a zombie not reaped yet counts as gone
    std::path::Path::new(&format!("/proc/{pid}")).exists()
        && !std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default().contains(") Z ")
}

#[test]
fn a_switch_starts_the_new_shell_and_ends_the_old_one_once_it_is_shown() {
    let setup = frontends_session(None);
    local(async {
        let session = connect(&setup.socket()).await;
        session.running().await;
        let frontends = connect_frontends(&setup.dir.join("f.sock")).await;
        // Installed, by name; the default runs, starting until its shell is on screen
        frontends.wait("the frontends", |h| h.ids == ["org.maia.a", "org.maia.b", "org.maia.crash"]).await;
        frontends.wait("Alpha starting", |h| h.active == "org.maia.a" && h.phase == Some(f::Phase::Starting)).await;
        let alpha = setup.wait_shell("org.maia.a", None).await;
        assert!(setup.log().iter().any(|l| l.ends_with("/frontends/Alpha/shell/Main.qml")), "{:?}", setup.log());
        frontends.shown("org.maia.a", alpha).await;
        frontends.wait("Alpha on screen", |h| h.phase == Some(f::Phase::Running)).await;

        // The switch: Beta's shell starts next to Alpha's, which goes once Beta's is on screen
        let switched = tokio::task::spawn_local(frontends.switch_to("org.maia.b"));
        let beta = setup.wait_shell("org.maia.b", None).await;
        frontends.wait("switching", |h| h.phase == Some(f::Phase::Switching) && h.pending == "org.maia.b").await;
        assert!(alive(alpha), "the old shell runs until the new one is shown");
        // Another switch meanwhile: busy
        assert_eq!(frontends.switch_to("org.maia.a").await, f::ErrorCode::Busy);
        // A shell that is not the switch's: ignored
        frontends.shown("org.maia.b", 1).await;
        frontends.shown("org.maia.b", beta).await;
        assert_eq!(switched.await.unwrap(), f::ErrorCode::None);
        frontends.wait("Beta active", |h| h.active == "org.maia.b" && h.pending.is_empty() && h.phase == Some(f::Phase::Running)).await;
        setup.wait_log(&format!("shell-stop {alpha} org.maia.a"));
        assert!(setup.chosen().contains("org.maia.b"), "{}", setup.chosen());
        // The session's shell is Beta's now: not started again for Alpha's end
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(setup.log().iter().filter(|l| l.starts_with("shell ")).count(), 2, "{:?}", setup.log());
        assert_eq!(frontends.switch_to("org.maia.b").await, f::ErrorCode::None);

        // A frontend that is not installed
        assert_eq!(frontends.switch_to("org.maia.gone").await, f::ErrorCode::NotFound);

        // A new shell that ends at once: Beta's stays
        assert_eq!(frontends.switch_to("org.maia.crash").await, f::ErrorCode::Failed);
        frontends.wait("Beta still", |h| h.active == "org.maia.b" && h.phase == Some(f::Phase::Running)).await;
        assert!(alive(beta));

        // A new shell that never shows itself: ended after switch_timeout, Beta's stays
        let switched = tokio::task::spawn_local(frontends.switch_to("org.maia.a"));
        let late = setup.wait_shell("org.maia.a", Some(alpha)).await;
        assert_eq!(switched.await.unwrap(), f::ErrorCode::Failed);
        assert!(!alive(late), "the late shell is ended");
        assert!(alive(beta));
        assert!(setup.chosen().contains("org.maia.b"));

        // The shell crashes: started again with the active frontend
        kill_hard(beta);
        let again = setup.wait_shell("org.maia.b", Some(beta)).await;
        assert_ne!(again, beta);
        frontends.wait("starting again", |h| h.phase == Some(f::Phase::Starting)).await;
        frontends.shown("org.maia.b", again).await;
        frontends.wait("on screen again", |h| h.phase == Some(f::Phase::Running)).await;
        assert_eq!(session.logout().await, s::ErrorCode::None);
    });
}

/// Ends a process with SIGKILL, through kill(1): the test needs no unsafe code
fn kill_hard(pid: u32) {
    Command::new("kill").args(["-KILL", &pid.to_string()]).status().unwrap();
}

#[test]
fn the_chosen_frontend_starts_the_session() {
    // The user's choice
    let setup = frontends_session(Some("org.maia.b"));
    local(async {
        connect(&setup.socket()).await.running().await;
        setup.wait_shell("org.maia.b", None).await;
    });
    drop(setup);
    // A choice that is not installed (any more): the default
    let setup = frontends_session(Some("org.maia.gone"));
    local(async {
        connect(&setup.socket()).await.running().await;
        setup.wait_shell("org.maia.a", None).await;
    });
}
