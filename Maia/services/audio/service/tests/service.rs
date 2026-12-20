//! The service as clients see it: the binary over its socket, a Cap'n Proto client, and a fake
//! PulseAudio server in this process (the real protocol; the user's sound is never touched).
//!
//! - What the state shows: the devices with their names, kinds and volumes, the default ones, no
//!   monitor of an output among the inputs, the application that plays, the card's profiles.
//! - Every request: volume (balance kept, never over 100 % without over-amplification), mute, the
//!   default device, the volume keys, an application's volume, mute and move, a profile, and
//!   errors for what does not exist.
//! - The server's own changes: a monitor unplugged, an application starting and ending; the server
//!   gone (unavailable) and back.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::time::Duration;

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use maia_audio::audio_capnp::{self as a, audio_service, listener};
use maia_fake_pulse::{self as fake, FakeServer, World};
use tokio_util::compat::TokioAsyncReadCompatExt;

#[derive(Clone, Debug, Default)]
struct Device {
    id: String,
    name: String,
    origin: String,
    kind: Option<a::DeviceKind>,
    available: bool,
    volume: f32,
    muted: bool,
    is_default: bool,
    active: bool,
    profiles: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct Stream {
    id: u32,
    app_name: String,
    device: String,
    volume: f32,
    muted: bool,
}

#[derive(Clone, Debug, Default)]
struct Seen {
    available: bool,
    server: String,
    outputs: Vec<Device>,
    inputs: Vec<Device>,
    streams: Vec<Stream>,
    active_profile: String,
    profiles: usize,
    max_volume: f32,
    over_amplification: bool,
}

impl Seen {
    fn output(&self, id: &str) -> Option<&Device> {
        self.outputs.iter().find(|d| d.id == id)
    }
}

struct Listener(Rc<RefCell<Vec<Seen>>>);

fn devices(list: capnp::struct_list::Reader<a::device::Owned>) -> Result<Vec<Device>, capnp::Error> {
    let mut out = Vec::new();
    for d in list {
        out.push(Device {
            id: d.get_id()?.to_string()?,
            name: d.get_name()?.to_string()?,
            origin: d.get_origin()?.to_string()?,
            kind: d.get_kind().ok(),
            available: d.get_available(),
            volume: d.get_volume(),
            muted: d.get_muted(),
            is_default: d.get_is_default(),
            active: d.get_active(),
            profiles: d.get_profiles()?.iter().map(|p| p.unwrap().to_string().unwrap()).collect(),
        });
    }
    Ok(out)
}

impl listener::Server for Listener {
    async fn changed(self: Rc<Self>, params: listener::ChangedParams, _: listener::ChangedResults) -> Result<(), capnp::Error> {
        let s = params.get()?.get_state()?;
        let mut streams = Vec::new();
        for st in s.get_streams()? {
            streams.push(Stream {
                id: st.get_id(),
                app_name: st.get_app_name()?.to_string()?,
                device: st.get_device()?.to_string()?,
                volume: st.get_volume(),
                muted: st.get_muted(),
            });
        }
        let cards = s.get_cards()?;
        let (active_profile, profiles) = match cards.iter().next() {
            Some(card) => (card.get_active_profile()?.to_string()?, card.get_profiles()?.len() as usize),
            None => (String::new(), 0),
        };
        self.0.borrow_mut().push(Seen {
            available: s.get_available(),
            server: s.get_server()?.to_string()?,
            outputs: devices(s.get_outputs()?)?,
            inputs: devices(s.get_inputs()?)?,
            streams,
            active_profile,
            profiles,
            max_volume: s.get_max_volume(),
            over_amplification: s.get_over_amplification(),
        });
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
    let dir = PathBuf::from(format!("/tmp/mas-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn start_service(dir: &Path) -> Killed {
    start_service_with(dir, &[])
}

fn start_service_with(dir: &Path, env: &[(&str, &Path)]) -> Killed {
    let child = Command::new(env!("CARGO_BIN_EXE_maia-audio-service"))
        .env_clear()
        .envs(env.iter().copied())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("XDG_RUNTIME_DIR", dir)
        .env("MAIA_AUDIO_SOCKET", dir.join("a.sock"))
        .env("MAIA_AUDIO_SETTINGS", dir.join("maia-audio-service.json"))
        .env("PULSE_SERVER", format!("unix:{}", dir.join("pulse.sock").display()))
        .stdin(Stdio::null())
        .spawn()
        .expect("starting the service");
    Killed(child)
}

async fn connect(dir: &Path) -> audio_service::Client {
    let path = dir.join("a.sock");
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
            let client: audio_service::Client = rpc.bootstrap(rpc_twoparty_capnp::Side::Server);
            tokio::task::spawn_local(rpc);
            return client;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the service did not start");
}

async fn watch(client: &audio_service::Client) -> (Rc<RefCell<Vec<Seen>>>, a::subscription::Client) {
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

fn error(result: a::result::Reader) -> a::ErrorCode {
    result.get_error().unwrap()
}

macro_rules! call {
    ($request:expr) => {{
        let response = $request.send().promise.await.unwrap();
        error(response.get().unwrap().get_result().unwrap())
    }};
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.001
}

#[tokio::test(flavor = "current_thread")]
async fn the_sound_as_clients_see_it() {
    let dir = temp_dir("fake");
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let server = FakeServer::start(&dir.join("pulse.sock"), World::laptop()).unwrap();
            let _service = start_service(&dir);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;

            // What the laptop has
            let state = wait_for(&seen, "the laptop's sound", |s| s.available && s.outputs.iter().filter(|d| d.available).count() == 2).await;
            assert!(state.server.contains("fake"));
            let speaker = state.output(fake::SPEAKER).unwrap();
            assert_eq!((speaker.name.as_str(), speaker.origin.as_str()), ("Speaker", "Raptor Lake-P/U/H cAVS"));
            assert_eq!(speaker.kind, Some(a::DeviceKind::Speakers));
            assert!(speaker.is_default && speaker.available && close(speaker.volume, 0.7));
            let hdmi = state.output(fake::HDMI).unwrap();
            assert_eq!((hdmi.kind, hdmi.available, hdmi.is_default), (Some(a::DeviceKind::Hdmi), true, false));
            // The microphone, not the speakers' monitor
            assert_eq!(state.inputs.len(), 1);
            assert_eq!((state.inputs[0].id.as_str(), state.inputs[0].kind), (fake::MIC, Some(a::DeviceKind::Microphone)));
            assert_eq!((state.streams.len(), state.streams[0].id, state.streams[0].app_name.as_str(), state.streams[0].device.as_str()), (1, 30, "Firefox", fake::SPEAKER));
            assert_eq!((state.active_profile.as_str(), state.profiles), (fake::SPEAKER_PROFILE, 4));
            assert!(close(state.max_volume, 1.0) && !state.over_amplification);

            // A volume: the balance kept, never over 100 % without over-amplification
            let mut request = client.set_volume_request();
            request.get().set_id(fake::SPEAKER);
            request.get().set_volume(0.4);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "the speakers at 40 %", |s| close(s.output(fake::SPEAKER).unwrap().volume, 0.4)).await;
            let mut request = client.set_volume_request();
            request.get().set_id(fake::SPEAKER);
            request.get().set_volume(1.4);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "the speakers at 100 %, not 140", |s| close(s.output(fake::SPEAKER).unwrap().volume, 1.0)).await;

            // Over-amplification: 140 % allowed; off again: back to 100 %
            let mut request = client.set_over_amplification_request();
            request.get().set_enabled(true);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "over-amplification", |s| s.over_amplification && close(s.max_volume, 1.5)).await;
            let mut request = client.set_volume_request();
            request.get().set_id(fake::SPEAKER);
            request.get().set_volume(1.4);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "the speakers at 140 %", |s| close(s.output(fake::SPEAKER).unwrap().volume, 1.4)).await;
            let mut request = client.set_over_amplification_request();
            request.get().set_enabled(false);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "back to 100 %", |s| !s.over_amplification && close(s.output(fake::SPEAKER).unwrap().volume, 1.0)).await;
            let settings = std::fs::read_to_string(dir.join("maia-audio-service.json")).unwrap();
            assert!(settings.contains("\"overAmplification\": false"), "{settings}");

            // The volume keys: a step down from 100 %, then up again and unmuted
            let mut request = client.set_muted_request();
            request.get().set_id(fake::SPEAKER);
            request.get().set_muted(true);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "muted", |s| s.output(fake::SPEAKER).unwrap().muted).await;
            let mut request = client.step_volume_request();
            request.get().set_steps(-2);
            let response = request.send().promise.await.unwrap();
            assert!(close(response.get().unwrap().get_volume(), 0.9));
            wait_for(&seen, "90 %, still muted", |s| close(s.output(fake::SPEAKER).unwrap().volume, 0.9) && s.output(fake::SPEAKER).unwrap().muted).await;
            let mut request = client.step_volume_request();
            request.get().set_steps(1);
            request.send().promise.await.unwrap();
            wait_for(&seen, "95 % and unmuted", |s| close(s.output(fake::SPEAKER).unwrap().volume, 0.95) && !s.output(fake::SPEAKER).unwrap().muted).await;

            // The monitor as the default output, the microphone muted
            let mut request = client.set_default_request();
            request.get().set_id(fake::HDMI);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "the monitor as the default", |s| s.output(fake::HDMI).unwrap().is_default && !s.output(fake::SPEAKER).unwrap().is_default).await;
            let mut request = client.set_muted_request();
            request.get().set_id(fake::MIC);
            request.get().set_muted(true);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "the microphone muted", |s| s.inputs[0].muted).await;

            // Firefox: quieter, muted, moved to the monitor
            let mut request = client.set_stream_volume_request();
            request.get().set_id(30);
            request.get().set_volume(0.5);
            assert_eq!(call!(request), a::ErrorCode::None);
            let mut request = client.set_stream_muted_request();
            request.get().set_id(30);
            request.get().set_muted(true);
            assert_eq!(call!(request), a::ErrorCode::None);
            let mut request = client.move_stream_request();
            request.get().set_id(30);
            request.get().set_device(fake::HDMI);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "Firefox quieter, muted, on the monitor", |s| {
                s.streams.first().is_some_and(|st| close(st.volume, 0.5) && st.muted && st.device == fake::HDMI)
            })
            .await;

            // The headphones' profile
            let mut request = client.set_profile_request();
            request.get().set_card(fake::CARD);
            request.get().set_profile(fake::HEADPHONES_PROFILE);
            assert_eq!(call!(request), a::ErrorCode::None);
            wait_for(&seen, "the headphones' profile", |s| s.active_profile == fake::HEADPHONES_PROFILE).await;

            // What does not exist
            let mut request = client.set_volume_request();
            request.get().set_id("nope");
            request.get().set_volume(0.5);
            assert_eq!(call!(request), a::ErrorCode::NotFound);
            let mut request = client.set_volume_request();
            request.get().set_id(fake::SPEAKER);
            request.get().set_volume(-1.0);
            assert_eq!(call!(request), a::ErrorCode::InvalidArgument);
            let mut request = client.set_profile_request();
            request.get().set_card(fake::CARD);
            request.get().set_profile("nope");
            assert_eq!(call!(request), a::ErrorCode::InvalidArgument);
            let mut request = client.move_stream_request();
            request.get().set_id(99);
            request.get().set_device(fake::HDMI);
            assert_eq!(call!(request), a::ErrorCode::NotFound);
            let mut request = client.set_default_request();
            request.get().set_id(&format!("{}.monitor", fake::SPEAKER));
            assert_eq!(call!(request), a::ErrorCode::NotFound);

            // The server's own changes: the monitor unplugged, an application starting and ending
            server.world.borrow_mut().plug_monitor(false);
            wait_for(&seen, "the monitor unplugged", |s| !s.output(fake::HDMI).unwrap().available).await;
            server.world.borrow_mut().add_stream(fake::playing(31, "Spotify", "spotify", "Song", 10));
            wait_for(&seen, "Spotify playing", |s| s.streams.iter().any(|st| st.app_name == "Spotify")).await;
            server.world.borrow_mut().remove_stream(31);
            wait_for(&seen, "Spotify gone", |s| s.streams.len() == 1).await;
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}

fn set_default_request(client: &audio_service::Client, id: &str) -> capnp::capability::Request<a::audio_service::set_default_params::Owned, a::audio_service::set_default_results::Owned> {
    let mut request = client.set_default_request();
    request.get().set_id(id);
    request
}

/// The user's laptop (Intel SOF, UCM): its speakers and its headphones are in two profiles of its
/// card. As in GNOME, both are always there to choose (when plugged in): choosing one of the other
/// profile switches the card, then makes it the default.
#[tokio::test(flavor = "current_thread")]
async fn the_headphones_jack() {
    let dir = temp_dir("jack");
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let server = FakeServer::start(&dir.join("pulse.sock"), World::laptop()).unwrap();
            let _service = start_service(&dir);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            let headphones_port = format!("port:{}:{}", fake::CARD, fake::HEADPHONES_PORT);
            let speaker_port = format!("port:{}:{}", fake::CARD, fake::SPEAKER_PORT);

            // The speakers' profile: the speakers and the monitor (named by what is plugged in);
            // the headphones' port there but not available (nothing in the jack)
            let state = wait_for(&seen, "the speakers' profile", |s| s.available && s.outputs.len() == 3).await;
            let speaker = state.output(fake::SPEAKER).unwrap();
            assert!(speaker.active && speaker.is_default);
            assert_eq!(speaker.profiles, vec![fake::SPEAKER_PROFILE.to_string()]);
            assert_eq!(state.output(fake::HDMI).unwrap().origin, "DELL U2725QE");
            let port = state.output(&headphones_port).unwrap();
            assert!(!port.available && !port.active);
            // The microphone is in both profiles ("Configuration"); pro-audio and off are not offered
            assert_eq!(state.inputs[0].profiles.len(), 2);

            // Headphones plugged in: they take the sound by themselves (their profile, then the
            // default), as on Windows; the laptop's speakers stay there to choose
            server.world.borrow_mut().plug_headphones(true);
            let state = wait_for(&seen, "the headphones as the default", |s| s.output(fake::HEADPHONES).is_some_and(|d| d.is_default && d.active)).await;
            assert_eq!(server.world.borrow().active_profile(), fake::HEADPHONES_PROFILE);
            let speaker = state.output(&speaker_port).unwrap();
            assert!(speaker.available && !speaker.active);

            // The speakers chosen with the headphones still in: they stay (only plugging in counts)
            assert_eq!(call!(set_default_request(&client, &speaker_port)), a::ErrorCode::None);
            wait_for(&seen, "the speakers chosen", |s| s.output(fake::SPEAKER).is_some_and(|d| d.is_default && d.active)).await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert!(seen.borrow().last().unwrap().output(fake::SPEAKER).unwrap().is_default);
            assert_eq!(server.world.borrow().active_profile(), fake::SPEAKER_PROFILE);

            // Pulled out then: they did not have the sound, nothing changes
            server.world.borrow_mut().plug_headphones(false);
            wait_for(&seen, "the headphones unplugged", |s| s.output(&headphones_port).is_some_and(|d| !d.available)).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(seen.borrow().last().unwrap().output(fake::SPEAKER).unwrap().is_default);

            // In again: the headphones; out: back to the speakers by themselves (their profile,
            // then the default), not to the monitor
            server.world.borrow_mut().plug_headphones(true);
            wait_for(&seen, "the headphones again", |s| s.output(fake::HEADPHONES).is_some_and(|d| d.is_default && d.active)).await;
            server.world.borrow_mut().plug_headphones(false);
            wait_for(&seen, "back to the speakers", |s| s.output(fake::SPEAKER).is_some_and(|d| d.is_default && d.active)).await;
            assert_eq!(server.world.borrow().active_profile(), fake::SPEAKER_PROFILE);

            // The monitor had the sound: the headphones take it, and give it back to the monitor
            assert_eq!(call!(set_default_request(&client, fake::HDMI)), a::ErrorCode::None);
            wait_for(&seen, "the monitor chosen", |s| s.output(fake::HDMI).is_some_and(|d| d.is_default)).await;
            server.world.borrow_mut().plug_headphones(true);
            wait_for(&seen, "the headphones over the monitor", |s| s.output(fake::HEADPHONES).is_some_and(|d| d.is_default && d.active)).await;
            server.world.borrow_mut().plug_headphones(false);
            wait_for(&seen, "back to the monitor", |s| s.output(fake::HDMI).is_some_and(|d| d.is_default)).await;
            assert_eq!(call!(set_default_request(&client, &speaker_port)), a::ErrorCode::None);
            wait_for(&seen, "the speakers as the default again", |s| s.output(fake::SPEAKER).is_some_and(|d| d.is_default && d.active)).await;

            // A port that does not exist
            assert_eq!(call!(set_default_request(&client, "port:nope:nope")), a::ErrorCode::NotFound);
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn headphones_already_in_at_the_start_take_nothing() {
    let dir = temp_dir("jack-in");
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let server = FakeServer::start(&dir.join("pulse.sock"), World::laptop()).unwrap();
            server.world.borrow_mut().plug_headphones(true);
            let _service = start_service(&dir);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            let headphones_port = format!("port:{}:{}", fake::CARD, fake::HEADPHONES_PORT);
            wait_for(&seen, "the headphones there", |s| s.output(&headphones_port).is_some_and(|d| d.available)).await;
            // Not a plugging in: the speakers the user had stay
            tokio::time::sleep(Duration::from_millis(500)).await;
            assert!(seen.borrow().last().unwrap().output(fake::SPEAKER).unwrap().is_default);
            assert_eq!(server.world.borrow().active_profile(), fake::SPEAKER_PROFILE);

            // Chosen by the user, then pulled out: the card's own speakers take the sound back
            assert_eq!(call!(set_default_request(&client, &headphones_port)), a::ErrorCode::None);
            wait_for(&seen, "the headphones chosen", |s| s.output(fake::HEADPHONES).is_some_and(|d| d.is_default && d.active)).await;
            server.world.borrow_mut().plug_headphones(false);
            wait_for(&seen, "back to the speakers", |s| s.output(fake::SPEAKER).is_some_and(|d| d.is_default && d.active)).await;
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn media_players_are_not_paused_on_pipewire() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("wpctl");
    // A wpctl of the test's: it writes down what it was asked
    let wpctl = dir.join("wpctl");
    std::fs::write(&wpctl, format!("#!/bin/sh\necho \"$@\" > {}\n", dir.join("wpctl.args").display())).unwrap();
    std::fs::set_permissions(&wpctl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            // The fake server is "PulseAudio (on PipeWire, fake)"
            let _server = FakeServer::start(&dir.join("pulse.sock"), World::laptop()).unwrap();
            let _service = start_service_with(&dir, &[("MAIA_AUDIO_WPCTL", &wpctl)]);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            wait_for(&seen, "the sound server", |s| s.available).await;
            for _ in 0..50 {
                if dir.join("wpctl.args").exists() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            let args = std::fs::read_to_string(dir.join("wpctl.args")).unwrap();
            assert_eq!(args.trim(), "settings linking.pause-playback false");
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "current_thread")]
async fn no_sound_server_then_one() {
    let dir = temp_dir("late");
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            // No server yet: the service runs, the state says so, requests are unavailable
            let _service = start_service(&dir);
            let client = connect(&dir).await;
            let (seen, _subscription) = watch(&client).await;
            wait_for(&seen, "no sound server", |s| !s.available && s.outputs.is_empty()).await;
            let mut request = client.step_volume_request();
            request.get().set_steps(1);
            let response = request.send().promise.await.unwrap();
            assert_eq!(error(response.get().unwrap().get_result().unwrap()), a::ErrorCode::NotFound);

            // The server comes: found within the retries (a second, then two)
            let _server = FakeServer::start(&dir.join("pulse.sock"), World::laptop()).unwrap();
            let state = wait_for(&seen, "the sound server found", |s| s.available && s.outputs.iter().filter(|d| d.available).count() == 2).await;
            assert_eq!(state.inputs.len(), 1);
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}
