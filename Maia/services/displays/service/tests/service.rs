//! The service as clients see it: the binary over its socket, a Cap'n Proto client.
//!
//! - With the fake backend (a laptop and a monitor): the state, a layout applied and remembered
//!   across a restart, a wrong layout refused.
//! - With the fake backend playing KWin: nothing stored, the primary screen through the compositor.
//! - With real compositors (each skipped when missing): Wayfire headless with two screens takes the
//!   default layout, then the user's, through wlr-output-management; KWin's virtual backend with
//!   two screens takes the user's layout through KDE's protocols, and remembers it itself across a
//!   restart.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use maia_displays::displays_capnp::{self as d, displays_listener, displays_service};
use tokio_util::compat::TokioAsyncReadCompatExt;

#[derive(Clone, Debug, Default)]
struct Screen {
    id: String,
    name: String,
    enabled: bool,
    x: i32,
    y: i32,
    scale: f64,
    width: u32,
    height: u32,
}

#[derive(Clone, Debug, Default)]
struct Seen {
    backend: String,
    available: bool,
    can_configure: bool,
    primary: String,
    remembered: bool,
    screens: Vec<Screen>,
}

struct Listener(Rc<RefCell<Vec<Seen>>>);

impl displays_listener::Server for Listener {
    async fn changed(self: Rc<Self>, params: displays_listener::ChangedParams, _: displays_listener::ChangedResults) -> Result<(), capnp::Error> {
        let s = params.get()?.get_state()?;
        let mut seen = Seen {
            backend: s.get_backend()?.to_string()?,
            available: s.get_available(),
            can_configure: s.get_can_configure(),
            primary: s.get_primary()?.to_string()?,
            remembered: s.get_remembered(),
            screens: Vec::new(),
        };
        for o in s.get_outputs()? {
            let modes = o.get_modes()?;
            let current = o.get_current_mode();
            let (width, height) = if current >= 0 {
                let m = modes.get(current as u32);
                (m.get_width(), m.get_height())
            } else {
                (0, 0)
            };
            seen.screens.push(Screen {
                id: o.get_id()?.to_string()?,
                name: o.get_name()?.to_string()?,
                enabled: o.get_enabled(),
                x: o.get_x(),
                y: o.get_y(),
                scale: o.get_scale(),
                width,
                height,
            });
        }
        self.0.borrow_mut().push(seen);
        Ok(())
    }
}

struct Killed(Child);
impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(format!("/tmp/mds-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start_service(dir: &Path, envs: &[(&str, &str)]) -> Killed {
    let mut command = Command::new(env!("CARGO_BIN_EXE_maia-displays-service"));
    command
        .env("MAIA_DISPLAYS_SOCKET", dir.join("d.sock"))
        .env("MAIA_DISPLAYS_SETTINGS", dir.join("maia-displays-service.json"))
        .stdin(Stdio::null());
    for (k, v) in envs {
        command.env(k, v);
    }
    Killed(command.spawn().expect("starting the service"))
}

async fn connect(dir: &Path) -> displays_service::Client {
    let path = dir.join("d.sock");
    for _ in 0..200 {
        if let Ok(stream) = tokio::net::UnixStream::connect(&path).await {
            let (reader, writer) = stream.compat().split();
            let network = twoparty::VatNetwork::new(
                futures::io::BufReader::new(reader),
                futures::io::BufWriter::new(writer),
                rpc_twoparty_capnp::Side::Client,
                Default::default(),
            );
            let mut rpc = RpcSystem::new(Box::new(network), None);
            let client: displays_service::Client = rpc.bootstrap(rpc_twoparty_capnp::Side::Server);
            tokio::task::spawn_local(rpc);
            return client;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the service did not start");
}

async fn watch(client: &displays_service::Client) -> (Rc<RefCell<Vec<Seen>>>, d::subscription::Client) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let mut request = client.watch_request();
    request.get().set_listener(capnp_rpc::new_client(Listener(seen.clone())));
    let subscription = request.send().promise.await.unwrap().get().unwrap().get_subscription().unwrap();
    (seen, subscription)
}

async fn wait_for(seen: &Rc<RefCell<Vec<Seen>>>, what: &str, test: impl Fn(&Seen) -> bool) -> Seen {
    for _ in 0..200 {
        if let Some(last) = seen.borrow().last().filter(|s| test(s)) {
            return last.clone();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{what}: {:?}", seen.borrow().last());
}

/// Sends a layout: (id, enabled, width, height, x, y, scale) per screen
async fn apply(client: &displays_service::Client, primary: &str, screens: &[(&str, bool, u32, u32, i32, i32, f64)], test_only: bool) -> (d::ErrorCode, String) {
    let mut request = client.apply_request();
    let mut p = request.get();
    p.set_test_only(test_only);
    let mut layout = p.init_layout();
    layout.set_primary(primary);
    let mut outputs = layout.init_outputs(screens.len() as u32);
    for (i, (id, enabled, width, height, x, y, scale)) in screens.iter().enumerate() {
        let mut o = outputs.reborrow().get(i as u32);
        o.set_id(id);
        o.set_enabled(*enabled);
        let mut mode = o.reborrow().init_mode();
        mode.set_width(*width);
        mode.set_height(*height);
        o.set_x(*x);
        o.set_y(*y);
        o.set_scale(*scale);
    }
    let response = request.send().promise.await.unwrap();
    let result = response.get().unwrap().get_result().unwrap();
    (result.get_error().unwrap(), result.get_message().unwrap().to_string().unwrap())
}

const LAPTOP: &str = "BOE 0x0A7C eDP-1";
const MONITOR: &str = "Dell Inc. DELL U2725QE 29JM934";

#[tokio::test(flavor = "current_thread")]
async fn fake_machine_default_apply_and_remember() {
    let dir = temp_dir("fake");
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let envs = [("MAIA_DISPLAYS_BACKEND", "fake")];
            {
                let _service = start_service(&dir, &envs);
                let client = connect(&dir).await;
                let (seen, _subscription) = watch(&client).await;
                // The default: the monitor primary at 0,0 at 1.5 (163 dpi), the laptop to its right
                let state = wait_for(&seen, "the default layout", |s| s.screens.len() == 2 && s.screens[0].id == MONITOR && s.screens[1].x == 2560).await;
                assert!(state.available && state.can_configure && !state.remembered);
                assert_eq!(state.primary, MONITOR);
                assert_eq!(state.screens[0].scale, 1.5);

                // A wrong layout: refused, nothing changes
                let (error, _) = apply(&client, MONITOR, &[(MONITOR, false, 3840, 2160, 0, 0, 1.0), (LAPTOP, false, 1920, 1080, 0, 0, 1.0)], false).await;
                assert_eq!(error, d::ErrorCode::InvalidArgument);
                let (error, _) = apply(&client, MONITOR, &[(MONITOR, true, 1234, 567, 0, 0, 1.0), (LAPTOP, true, 1920, 1080, 0, 0, 1.0)], false).await;
                assert_eq!(error, d::ErrorCode::InvalidArgument);

                // A test only: taken, nothing changes
                let (error, _) = apply(&client, LAPTOP, &[(LAPTOP, true, 1920, 1080, 0, 0, 1.0), (MONITOR, true, 2560, 1440, 1920, 0, 1.0)], true).await;
                assert_eq!(error, d::ErrorCode::None);
                assert!(!seen.borrow().last().unwrap().remembered);

                // The user's layout: the laptop on the left and primary, the monitor at 1440p
                let (error, message) = apply(&client, LAPTOP, &[(LAPTOP, true, 1920, 1080, 0, 0, 1.0), (MONITOR, true, 2560, 1440, 1920, 0, 1.0)], false).await;
                assert_eq!(error, d::ErrorCode::None, "{message}");
                let state = wait_for(&seen, "the user's layout", |s| s.remembered && s.primary == LAPTOP).await;
                let monitor = state.screens.iter().find(|s| s.id == MONITOR).unwrap();
                assert_eq!((monitor.x, monitor.width, monitor.scale), (1920, 2560, 1.0));
            }
            // Started again: the set's remembered layout
            let _service = start_service(&dir, &envs);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            let state = wait_for(&seen, "the remembered layout after a restart", |s| s.remembered && s.primary == LAPTOP
                && s.screens.iter().any(|m| m.id == MONITOR && m.x == 1920 && m.width == 2560)).await;
            assert_eq!(state.screens[0].id, LAPTOP);
            let file = std::fs::read_to_string(dir.join("maia-displays-service.json")).unwrap();
            assert!(file.contains(MONITOR) && file.contains("\"primary\""));

            // The primary screen chosen on its own
            let mut request = client.set_primary_request();
            request.get().set_id(MONITOR);
            let response = request.send().promise.await.unwrap();
            assert_eq!(response.get().unwrap().get_result().unwrap().get_error().unwrap(), d::ErrorCode::None);
            wait_for(&seen, "the new primary screen", |s| s.primary == MONITOR).await;
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}

async fn set_primary(client: &displays_service::Client, id: &str) -> d::ErrorCode {
    let mut request = client.set_primary_request();
    request.get().set_id(id);
    let response = request.send().promise.await.unwrap();
    response.get().unwrap().get_result().unwrap().get_error().unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn a_compositor_that_remembers_is_left_to_do_so() {
    let dir = temp_dir("fake-kde");
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _service = start_service(&dir, &[("MAIA_DISPLAYS_BACKEND", "fake-kde")]);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            // As the compositor has them: no default applied, its primary screen (the laptop)
            let state = wait_for(&seen, "the screens as they are", |s| s.screens.len() == 2).await;
            assert_eq!(state.backend, "fake-kde");
            assert_eq!(state.primary, LAPTOP);
            assert!(state.remembered);
            assert_eq!(state.screens.iter().find(|m| m.id == MONITOR).unwrap().x, 1920);

            // The primary screen goes through the compositor
            assert_eq!(set_primary(&client, MONITOR).await, d::ErrorCode::None);
            wait_for(&seen, "the compositor's new primary screen", |s| s.primary == MONITOR).await;
            let (error, message) = apply(&client, LAPTOP, &[(LAPTOP, true, 1920, 1080, 0, 0, 1.25), (MONITOR, true, 3840, 2160, 1536, 0, 1.5)], false).await;
            assert_eq!(error, d::ErrorCode::None, "{message}");
            wait_for(&seen, "the layout taken", |s| s.primary == LAPTOP && s.screens.iter().any(|m| m.id == LAPTOP && m.scale == 1.25)).await;
            // Nothing stored by the service
            assert!(!dir.join("maia-displays-service.json").exists());
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// KWin's virtual backend with two 1920x1080 screens (Virtual-0, Virtual-1), its settings in
/// `dir`/config; None without kwin_wayland. Without a session bus of its own: nothing of the user's.
fn start_kwin(dir: &Path) -> Option<(Killed, String)> {
    if Command::new("kwin_wayland").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        eprintln!("no kwin_wayland: the KWin test is skipped");
        return None;
    }
    let runtime = dir.join("run");
    std::fs::create_dir_all(&runtime).unwrap();
    std::fs::create_dir_all(dir.join("config")).unwrap();
    let display = "wayland-mds".to_string();
    let _ = std::fs::remove_file(runtime.join(&display));
    let child = Command::new("kwin_wayland")
        .args(["--virtual", "--no-lockscreen", "--no-global-shortcuts", "--no-kactivities"])
        .args(["--socket", &display, "--width", "1920", "--height", "1080", "--output-count", "2"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("KWIN_COMPOSE", "Q")
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let child = Killed(child);
    for _ in 0..200 {
        if runtime.join(&display).exists() {
            return Some((child, display));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    None
}

#[tokio::test(flavor = "current_thread")]
async fn kwin_takes_the_layouts_and_remembers_them() {
    let dir = temp_dir("kwin");
    let Some((kwin, display)) = start_kwin(&dir) else { return };
    let runtime = dir.join("run").to_string_lossy().to_string();
    let envs = [("XDG_RUNTIME_DIR", runtime.as_str()), ("WAYLAND_DISPLAY", display.as_str())];
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            {
                // "auto": KWin's protocols
                let _service = start_service(&dir, &envs);
                let client = connect(&dir).await;
                let (seen, _subscription) = watch(&client).await;
                let state = wait_for(&seen, "KWin's screens", |s| s.screens.len() == 2).await;
                assert_eq!(state.backend, "kde");
                assert!(state.can_configure && state.remembered);
                // KWin's order: the first screen primary
                assert_eq!(state.primary, "Virtual-0");
                assert!(state.screens.iter().all(|m| m.width == 1920 && m.height == 1080 && m.enabled));

                // The user's layout: the second screen on the left at 150 % and primary
                let (error, message) = apply(&client, "Virtual-1", &[("Virtual-1", true, 1920, 1080, 0, 0, 1.5), ("Virtual-0", true, 1920, 1080, 1280, 0, 1.0)], false).await;
                assert_eq!(error, d::ErrorCode::None, "{message}");
                wait_for(&seen, "KWin with the user's layout", |s| {
                    s.primary == "Virtual-1"
                        && s.screens.iter().any(|m| m.name == "Virtual-1" && m.x == 0 && m.scale == 1.5)
                        && s.screens.iter().any(|m| m.name == "Virtual-0" && m.x == 1280)
                })
                .await;

                // The primary screen alone: KWin's order changes, the layout does not
                assert_eq!(set_primary(&client, "Virtual-0").await, d::ErrorCode::None);
                let state = wait_for(&seen, "KWin's new primary screen", |s| s.primary == "Virtual-0").await;
                assert!(state.screens.iter().any(|m| m.name == "Virtual-1" && m.x == 0 && m.scale == 1.5));

                // The second screen turned off, then on again (KWin keeps it listed while off)
                let (error, message) = apply(&client, "Virtual-0", &[("Virtual-1", false, 1920, 1080, 0, 0, 1.5), ("Virtual-0", true, 1920, 1080, 0, 0, 1.0)], false).await;
                assert_eq!(error, d::ErrorCode::None, "{message}");
                wait_for(&seen, "KWin with the second screen off", |s| s.screens.iter().any(|m| m.name == "Virtual-1" && !m.enabled)).await;
                let (error, message) = apply(&client, "Virtual-0", &[("Virtual-1", true, 1920, 1080, 0, 0, 1.5), ("Virtual-0", true, 1920, 1080, 1280, 0, 1.0)], false).await;
                assert_eq!(error, d::ErrorCode::None, "{message}");
                wait_for(&seen, "KWin with the second screen on again", |s| {
                    s.screens.iter().any(|m| m.name == "Virtual-1" && m.enabled && m.x == 0 && m.scale == 1.5)
                })
                .await;

                // A mode the screen does not have: refused before KWin sees it
                let (error, _) = apply(&client, "Virtual-0", &[("Virtual-1", true, 1920, 1080, 0, 0, 1.5), ("Virtual-0", true, 1280, 720, 1280, 0, 1.0)], false).await;
                assert_eq!(error, d::ErrorCode::InvalidArgument);
            }
            // KWin remembers, not the service
            assert!(!dir.join("maia-displays-service.json").exists());
            let config = std::fs::read_to_string(dir.join("config/kwinoutputconfig.json")).unwrap_or_default();
            assert!(config.contains("1.5"), "kwinoutputconfig.json: {config}");

            // KWin started again: the same layout and primary screen, from its own settings
            drop(kwin);
            let Some((_kwin, display)) = start_kwin(&dir) else { panic!("KWin did not start again") };
            let envs = [("XDG_RUNTIME_DIR", runtime.as_str()), ("WAYLAND_DISPLAY", display.as_str())];
            let _service = start_service(&dir, &envs);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            wait_for(&seen, "KWin's remembered layout", |s| {
                s.primary == "Virtual-0" && s.screens.iter().any(|m| m.name == "Virtual-1" && m.x == 0 && m.scale == 1.5)
            })
            .await;
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wayfire headless with two screens; None without wayfire
fn start_wayfire(dir: &Path) -> Option<(Killed, String)> {
    if Command::new("wayfire").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        eprintln!("no wayfire: the compositor test is skipped");
        return None;
    }
    let runtime = dir.join("run");
    std::fs::create_dir_all(&runtime).unwrap();
    std::fs::write(
        dir.join("wayfire.ini"),
        "[core]\nplugins = ipc\n\n[output:HEADLESS-1]\nmode = 1920x1080@60000\nposition = 0,0\n\n[output:HEADLESS-2]\nmode = 2560x1440@60000\nposition = 1920,0\n",
    )
    .unwrap();
    let child = Command::new("wayfire")
        .arg("-c")
        .arg(dir.join("wayfire.ini"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("WLR_BACKENDS", "headless")
        .env("WLR_HEADLESS_OUTPUTS", "2")
        .env("WLR_LIBINPUT_NO_DEVICES", "1")
        .env("WLR_RENDERER", "pixman")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    for _ in 0..200 {
        if let Some(display) = std::fs::read_dir(&runtime).ok()?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).find(|n| n.starts_with("wayland-") && !n.ends_with(".lock")) {
            std::thread::sleep(Duration::from_millis(300));
            return Some((Killed(child), display));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    None
}

#[tokio::test(flavor = "current_thread")]
async fn wayfire_takes_the_layouts() {
    let dir = temp_dir("wayfire");
    let Some((_wayfire, display)) = start_wayfire(&dir) else { return };
    let runtime = dir.join("run").to_string_lossy().to_string();
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _service = start_service(&dir, &[("XDG_RUNTIME_DIR", &runtime), ("WAYLAND_DISPLAY", &display)]);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            // The default: the larger screen primary at 0,0, the other to its right
            let state = wait_for(&seen, "Wayfire with the default layout", |s| {
                s.screens.len() == 2 && s.screens.iter().any(|m| m.name == "HEADLESS-2" && m.x == 0) && s.screens.iter().any(|m| m.name == "HEADLESS-1" && m.x == 2560)
            })
            .await;
            assert!(state.can_configure);
            let big = state.screens.iter().find(|m| m.name == "HEADLESS-2").unwrap().id.clone();
            let small = state.screens.iter().find(|m| m.name == "HEADLESS-1").unwrap().id.clone();
            assert_eq!(state.primary, big);

            // The user's layout: the small one above the big one, at 1.5
            let (error, message) = apply(&client, &small, &[(&small, true, 1920, 1080, 0, 0, 1.5), (&big, true, 2560, 1440, 0, 720, 1.0)], false).await;
            assert_eq!(error, d::ErrorCode::None, "{message}");
            let state = wait_for(&seen, "Wayfire with the user's layout", |s| {
                s.screens.iter().any(|m| m.id == small && m.scale == 1.5 && m.y == 0) && s.screens.iter().any(|m| m.id == big && m.y == 720)
            })
            .await;
            assert_eq!(state.primary, small);

            // The big one turned off, then on again (still listed while off: the way back to it)
            let (error, message) = apply(&client, &small, &[(&small, true, 1920, 1080, 0, 0, 1.5), (&big, false, 2560, 1440, 0, 720, 1.0)], false).await;
            assert_eq!(error, d::ErrorCode::None, "{message}");
            wait_for(&seen, "Wayfire with the big screen off", |s| s.screens.iter().any(|m| m.id == big && !m.enabled)).await;
            let (error, message) = apply(&client, &small, &[(&small, true, 1920, 1080, 0, 0, 1.5), (&big, true, 2560, 1440, 0, 720, 1.0)], false).await;
            assert_eq!(error, d::ErrorCode::None, "{message}");
            wait_for(&seen, "Wayfire with the big screen on again", |s| {
                s.screens.iter().any(|m| m.id == big && m.enabled && m.y == 720 && m.width == 2560)
            })
            .await;
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}
