//! The service as a shell meets it: its program started with a home of its own (folders, the
//! trash and the XDG folders in a temporary directory), a client over Cap'n Proto.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::process::{Child, Command};
use std::rc::Rc;
use std::time::{Duration, Instant};

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp::Side, twoparty};
use futures::AsyncReadExt;
use maia_files::files_capnp::{
    ConflictChoice, ConflictPolicy, PlaceKind, TransferMode, directory_listener, entry, file_service, job_listener, places_listener,
    subscription, trash_listener, trashed_entry,
};
use tokio_util::compat::TokioAsyncReadCompatExt;

const TIMEOUT: Duration = Duration::from_secs(10);

// --- The service in a sandbox ---

struct Sandbox {
    root: PathBuf,
    home: PathBuf,
    child: Child,
    socket: PathBuf,
}

impl Sandbox {
    fn start(name: &str) -> Sandbox {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("files-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        let home = root.join("home");
        std::fs::create_dir_all(home.join(".local/share")).unwrap();
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        std::fs::create_dir_all(home.join("Music")).unwrap();
        std::fs::write(
            home.join(".config/user-dirs.dirs"),
            "XDG_DOCUMENTS_DIR=\"$HOME/Documents\"\nXDG_MUSIC_DIR=\"$HOME/Music\"\nXDG_DESKTOP_DIR=\"$HOME/\"\n",
        )
        .unwrap();
        // A socket path stays short (108 bytes at most): the runtime directory, not the target one
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
        let socket = runtime.join(format!("mfs-test-{}-{name}.sock", std::process::id()));
        let child = Command::new(env!("CARGO_BIN_EXE_maia-files-service"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &home)
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_DIRS", "/usr/share")
            .env("LANG", "C.UTF-8")
            .env("MAIA_FILES_SOCKET", &socket)
            .spawn()
            .expect("starting maia-files-service");
        let started = Instant::now();
        while std::os::unix::net::UnixStream::connect(&socket).is_err() {
            assert!(started.elapsed() < TIMEOUT, "the service did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        Sandbox { root, home, child, socket }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.home.join(relative)
    }

    fn text(&self, relative: &str) -> String {
        let path = if relative.is_empty() { self.home.clone() } else { self.path(relative) };
        path.to_string_lossy().into_owned()
    }

    async fn connect(&self) -> file_service::Client {
        let stream = tokio::net::UnixStream::connect(&self.socket).await.unwrap();
        let (reader, writer) = stream.compat().split();
        let network = twoparty::VatNetwork::new(
            futures::io::BufReader::new(reader),
            futures::io::BufWriter::new(writer),
            Side::Client,
            Default::default(),
        );
        let mut rpc = RpcSystem::new(Box::new(network), None);
        let client: file_service::Client = rpc.bootstrap(Side::Server);
        tokio::task::spawn_local(async move {
            let _ = rpc.await;
        });
        client
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // Our own child, by its handle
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

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < TIMEOUT, "waiting for {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

// --- What the client sees ---

#[derive(Clone, Debug, Default)]
struct Seen {
    name: String,
    is_dir: bool,
    size: u64,
    mime_type: String,
    type_name: String,
    icon_name: String,
    location: String,
    can_write: bool,
}

fn seen(e: entry::Reader) -> Seen {
    let text = |t: capnp::Result<capnp::text::Reader>| t.unwrap().to_string().unwrap();
    Seen {
        name: text(e.get_name()),
        is_dir: e.get_is_dir(),
        size: e.get_size(),
        mime_type: text(e.get_mime_type()),
        type_name: text(e.get_type_name()),
        icon_name: text(e.get_icon_name()),
        location: text(e.get_location()),
        can_write: e.get_can_write(),
    }
}

#[derive(Default)]
struct Folder {
    entries: BTreeMap<String, Seen>,
    batches: Vec<usize>,
    done: Option<u32>,
    failed: Option<String>,
    added: usize,
    removed: usize,
    changed: usize,
}

#[derive(Clone, Default)]
struct FolderListener(Rc<RefCell<Folder>>);

impl directory_listener::Server for FolderListener {
    async fn batch(self: Rc<Self>, params: directory_listener::BatchParams, _: directory_listener::BatchResults) -> Result<(), capnp::Error> {
        let entries = params.get()?.get_entries()?;
        let mut folder = self.0.borrow_mut();
        folder.batches.push(entries.len() as usize);
        for e in entries.iter() {
            let e = seen(e);
            folder.entries.insert(e.name.clone(), e);
        }
        Ok(())
    }
    async fn snapshot_done(self: Rc<Self>, params: directory_listener::SnapshotDoneParams, _: directory_listener::SnapshotDoneResults) -> Result<(), capnp::Error> {
        self.0.borrow_mut().done = Some(params.get()?.get_count());
        Ok(())
    }
    async fn added(self: Rc<Self>, params: directory_listener::AddedParams, _: directory_listener::AddedResults) -> Result<(), capnp::Error> {
        let mut folder = self.0.borrow_mut();
        for e in params.get()?.get_entries()?.iter() {
            let e = seen(e);
            folder.added += 1;
            folder.entries.insert(e.name.clone(), e);
        }
        Ok(())
    }
    async fn removed(self: Rc<Self>, params: directory_listener::RemovedParams, _: directory_listener::RemovedResults) -> Result<(), capnp::Error> {
        let mut folder = self.0.borrow_mut();
        for name in params.get()?.get_names()?.iter() {
            folder.removed += 1;
            folder.entries.remove(name?.to_str()?);
        }
        Ok(())
    }
    async fn changed(self: Rc<Self>, params: directory_listener::ChangedParams, _: directory_listener::ChangedResults) -> Result<(), capnp::Error> {
        let mut folder = self.0.borrow_mut();
        for e in params.get()?.get_entries()?.iter() {
            let e = seen(e);
            folder.changed += 1;
            folder.entries.insert(e.name.clone(), e);
        }
        Ok(())
    }
    async fn failed(self: Rc<Self>, params: directory_listener::FailedParams, _: directory_listener::FailedResults) -> Result<(), capnp::Error> {
        self.0.borrow_mut().failed = Some(params.get()?.get_message()?.to_string()?);
        Ok(())
    }
}

async fn watch(files: &file_service::Client, path: &str) -> (FolderListener, subscription::Client) {
    let listener = FolderListener::default();
    let mut request = files.watch_directory_request();
    request.get().set_path(path);
    request.get().set_listener(capnp_rpc::new_client(listener.clone()));
    let reply = request.send().promise.await.unwrap();
    (listener, reply.get().unwrap().get_subscription().unwrap())
}

#[derive(Default)]
struct Job {
    progress: usize,
    conflicts: Vec<(String, String)>,
    answers: VecDeque<(ConflictChoice, bool)>,
    finished: Option<(bool, String, Vec<String>)>,
}

#[derive(Clone, Default)]
struct JobListener(Rc<RefCell<Job>>);

impl JobListener {
    fn answering(answers: &[(ConflictChoice, bool)]) -> JobListener {
        let listener = JobListener::default();
        listener.0.borrow_mut().answers = answers.iter().copied().collect();
        listener
    }

    /// Waits for the end: ok, the message, the paths created
    async fn finished(&self) -> (bool, String, Vec<String>) {
        until("the end of the job", || self.0.borrow().finished.is_some()).await;
        self.0.borrow().finished.clone().unwrap()
    }
}

impl job_listener::Server for JobListener {
    async fn progress(self: Rc<Self>, _: job_listener::ProgressParams, _: job_listener::ProgressResults) -> Result<(), capnp::Error> {
        self.0.borrow_mut().progress += 1;
        Ok(())
    }
    async fn conflict(self: Rc<Self>, params: job_listener::ConflictParams, mut results: job_listener::ConflictResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let mut job = self.0.borrow_mut();
        job.conflicts.push((seen(params.get_source()?).name, seen(params.get_existing()?).name));
        let (choice, for_all) = job.answers.pop_front().unwrap_or((ConflictChoice::Cancel, true));
        results.get().set_choice(choice);
        results.get().set_for_all(for_all);
        Ok(())
    }
    async fn finished(self: Rc<Self>, params: job_listener::FinishedParams, _: job_listener::FinishedResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let result = params.get_result()?;
        let created = params.get_created()?.iter().map(|t| t.unwrap().to_string().unwrap()).collect();
        self.0.borrow_mut().finished = Some((result.get_ok(), result.get_message()?.to_string()?, created));
        Ok(())
    }
}

async fn transfer(
    files: &file_service::Client,
    sources: &[String],
    destination: &str,
    mode: TransferMode,
    conflicts: ConflictPolicy,
    listener: &JobListener,
) -> subscription::Client {
    let mut request = files.transfer_request();
    {
        let mut list = request.get().init_sources(sources.len() as u32);
        for (i, s) in sources.iter().enumerate() {
            list.set(i as u32, s);
        }
    }
    request.get().set_destination(destination);
    request.get().set_mode(mode);
    request.get().set_conflicts(conflicts);
    request.get().set_listener(capnp_rpc::new_client(listener.clone()));
    request.send().promise.await.unwrap().get().unwrap().get_job().unwrap()
}

// --- The tests ---

#[test]
fn places_info_and_a_single_entry() {
    let sandbox = Sandbox::start("places");
    local(async {
        let files = sandbox.connect().await;
        let info = files.info_request().send().promise.await.unwrap();
        assert_eq!(info.get().unwrap().get_home_path().unwrap().to_str().unwrap(), sandbox.home.to_str().unwrap());

        let places = files.places_request().send().promise.await.unwrap();
        let places: Vec<(String, PlaceKind, String)> = places
            .get()
            .unwrap()
            .get_places()
            .unwrap()
            .iter()
            .map(|p| (p.get_path().unwrap().to_string().unwrap(), p.get_kind().unwrap(), p.get_icon_name().unwrap().to_string().unwrap()))
            .collect();
        // Home first; a Desktop folder that is the home itself is no place of its own
        assert_eq!(
            places,
            [
                (sandbox.text(""), PlaceKind::Home, "user-home".into()),
                (sandbox.text("Documents"), PlaceKind::Documents, "folder-documents".into()),
                (sandbox.text("Music"), PlaceKind::Music, "folder-music".into()),
            ]
        );

        std::fs::write(sandbox.path("Documents/report.pdf"), b"%PDF-1.4").unwrap();
        let mut request = files.stat_request();
        request.get().set_path(sandbox.text("Documents/report.pdf"));
        let reply = request.send().promise.await.unwrap();
        let reply = reply.get().unwrap();
        assert!(reply.get_result().unwrap().get_ok());
        let entry = seen(reply.get_entry().unwrap());
        assert_eq!((entry.mime_type.as_str(), entry.icon_name.as_str(), entry.size), ("application/pdf", "application-pdf", 8));
        assert_eq!(entry.type_name, "PDF document");
        assert_eq!(entry.location, sandbox.text("Documents"));

        let mut request = files.stat_request();
        request.get().set_path(sandbox.text("nothing"));
        assert!(!request.send().promise.await.unwrap().get().unwrap().get_result().unwrap().get_ok());
        // Relative paths never reach the disk
        let mut request = files.stat_request();
        request.get().set_path("Documents");
        assert!(request.send().promise.await.is_err());

        let drives = files.drives_request().send().promise.await.unwrap();
        assert!(drives.get().unwrap().get_drives().unwrap().iter().any(|d| d.get_is_root()));
    });
}

#[test]
fn a_folder_in_batches_then_its_changes() {
    let sandbox = Sandbox::start("watch");
    let dir = sandbox.path("many");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for i in 0..1500 {
        std::fs::write(dir.join(format!("file-{i:04}.txt")), "x").unwrap();
    }
    local(async {
        let files = sandbox.connect().await;
        let (folder, subscription) = watch(&files, &sandbox.text("many")).await;
        until("the first list", || folder.0.borrow().done.is_some()).await;
        {
            let f = folder.0.borrow();
            assert_eq!(f.done, Some(1501));
            assert_eq!(f.entries.len(), 1501);
            // A small first batch: the folder shows at once
            assert!(f.batches[0] <= 100, "{:?}", f.batches);
            assert!(f.batches.len() >= 2);
            let sub = &f.entries["sub"];
            assert!(sub.is_dir && sub.can_write);
            assert_eq!(f.entries["file-0000.txt"].mime_type, "text/plain");
        }

        std::fs::write(dir.join("new.png"), b"\x89PNG").unwrap();
        until("a new file", || folder.0.borrow().entries.contains_key("new.png")).await;
        assert_eq!(folder.0.borrow().entries["new.png"].mime_type, "image/png");
        std::fs::write(dir.join("file-0001.txt"), "longer").unwrap();
        until("a change", || folder.0.borrow().entries["file-0001.txt"].size == 6).await;
        std::fs::remove_file(dir.join("file-0002.txt")).unwrap();
        until("a removal", || !folder.0.borrow().entries.contains_key("file-0002.txt")).await;
        std::fs::rename(dir.join("file-0003.txt"), dir.join("renamed.txt")).unwrap();
        until("a rename", || {
            let f = folder.0.borrow();
            f.entries.contains_key("renamed.txt") && !f.entries.contains_key("file-0003.txt")
        })
        .await;

        // 300 files at once: a few messages, not 300
        let added_before = folder.0.borrow().added;
        for i in 0..300 {
            std::fs::write(dir.join(format!("burst-{i}")), "").unwrap();
        }
        until("the burst", || folder.0.borrow().entries.len() == 1501 + 1 - 1 + 300).await;
        assert_eq!(folder.0.borrow().added - added_before, 300);

        // Cancelled: no more changes
        subscription.cancel_request().send().promise.await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        std::fs::write(dir.join("after.txt"), "").unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!folder.0.borrow().entries.contains_key("after.txt"));
    });
}

#[test]
fn a_folder_that_is_not_there() {
    let sandbox = Sandbox::start("missing");
    local(async {
        let files = sandbox.connect().await;
        let (folder, _subscription) = watch(&files, &sandbox.text("nothing")).await;
        until("the failure", || folder.0.borrow().failed.is_some()).await;
        assert!(folder.0.borrow().failed.as_ref().unwrap().contains("does not exist"));
    });
}

#[test]
fn new_folders_and_new_names() {
    let sandbox = Sandbox::start("names");
    local(async {
        let files = sandbox.connect().await;
        let create = |name: &str| {
            let mut request = files.create_folder_request();
            request.get().set_parent(sandbox.text("Documents"));
            request.get().set_base_name(name);
            request.send().promise
        };
        let first = create("New Folder").await.unwrap();
        assert_eq!(first.get().unwrap().get_name().unwrap().to_str().unwrap(), "New Folder");
        let second = create("New Folder").await.unwrap();
        assert_eq!(second.get().unwrap().get_name().unwrap().to_str().unwrap(), "New Folder (2)");
        assert!(sandbox.path("Documents/New Folder (2)").is_dir());
        let bad = create("a/b").await.unwrap();
        assert!(!bad.get().unwrap().get_result().unwrap().get_ok());

        let rename = |old: &str, new: &str| {
            let mut request = files.rename_request();
            request.get().set_parent(sandbox.text("Documents"));
            request.get().set_old_name(old);
            request.get().set_new_name(new);
            request.send().promise
        };
        let taken = rename("New Folder (2)", "New Folder").await.unwrap();
        let taken = taken.get().unwrap().get_result().unwrap();
        assert!(!taken.get_ok());
        assert!(taken.get_message().unwrap().to_str().unwrap().contains("already"));
        assert!(rename("New Folder (2)", "Photos").await.unwrap().get().unwrap().get_result().unwrap().get_ok());
        assert!(sandbox.path("Documents/Photos").is_dir());
        // Only the case changes
        assert!(rename("Photos", "photos").await.unwrap().get().unwrap().get_result().unwrap().get_ok());
        assert!(std::fs::read_dir(sandbox.path("Documents")).unwrap().any(|e| e.unwrap().file_name() == "photos"));
    });
}

#[test]
fn copy_and_move_with_conflicts() {
    let sandbox = Sandbox::start("transfer");
    std::fs::create_dir_all(sandbox.path("from/album/inner")).unwrap();
    std::fs::write(sandbox.path("from/a.txt"), "new a").unwrap();
    std::fs::write(sandbox.path("from/b.txt"), "new b").unwrap();
    std::fs::write(sandbox.path("from/album/one.jpg"), "1").unwrap();
    std::fs::write(sandbox.path("from/album/inner/two.jpg"), "2").unwrap();
    std::fs::create_dir_all(sandbox.path("to")).unwrap();
    std::fs::write(sandbox.path("to/a.txt"), "old a").unwrap();
    std::fs::write(sandbox.path("to/b.txt"), "old b").unwrap();
    local(async {
        let files = sandbox.connect().await;
        let sources = [sandbox.text("from/a.txt"), sandbox.text("from/b.txt"), sandbox.text("from/album")];

        // a.txt: keep both; b.txt: replace
        let job = JobListener::answering(&[(ConflictChoice::KeepBoth, false), (ConflictChoice::Replace, false)]);
        let _handle = transfer(&files, &sources, &sandbox.text("to"), TransferMode::Copy, ConflictPolicy::Ask, &job).await;
        let (ok, _, created) = job.finished().await;
        assert!(ok);
        assert_eq!(job.0.borrow().conflicts, [("a.txt".to_string(), "a.txt".to_string()), ("b.txt".into(), "b.txt".into())]);
        assert_eq!(created, [sandbox.text("to/a (2).txt"), sandbox.text("to/b.txt"), sandbox.text("to/album")]);
        assert_eq!(std::fs::read_to_string(sandbox.path("to/a.txt")).unwrap(), "old a");
        assert_eq!(std::fs::read_to_string(sandbox.path("to/a (2).txt")).unwrap(), "new a");
        assert_eq!(std::fs::read_to_string(sandbox.path("to/b.txt")).unwrap(), "new b");
        assert_eq!(std::fs::read_to_string(sandbox.path("to/album/inner/two.jpg")).unwrap(), "2");
        assert!(sandbox.path("from/a.txt").exists());

        // Copied again, skipped for all: nothing changes
        let job = JobListener::answering(&[(ConflictChoice::Skip, true)]);
        let _handle = transfer(&files, &sources, &sandbox.text("to"), TransferMode::Copy, ConflictPolicy::Ask, &job).await;
        let (ok, _, created) = job.finished().await;
        assert!(ok && created.is_empty());
        assert_eq!(job.0.borrow().conflicts.len(), 1);

        // Cancelled at the question: the job ends, not ok
        let job = JobListener::answering(&[(ConflictChoice::Cancel, false)]);
        let _handle = transfer(&files, &sources, &sandbox.text("to"), TransferMode::Copy, ConflictPolicy::Ask, &job).await;
        assert!(!job.finished().await.0);

        // A copy into the folder it lies in: a second one beside it
        let job = JobListener::default();
        let _handle = transfer(&files, &[sandbox.text("to/b.txt")], &sandbox.text("to"), TransferMode::Copy, ConflictPolicy::Ask, &job).await;
        assert_eq!(job.finished().await.2, [sandbox.text("to/b (2).txt")]);

        // A move: gone from where it was; a folder merged into the one of the same name
        std::fs::write(sandbox.path("from/album/three.jpg"), "3").unwrap();
        let job = JobListener::default();
        let _handle =
            transfer(&files, &[sandbox.text("from/album")], &sandbox.text("to"), TransferMode::Move, ConflictPolicy::Replace, &job).await;
        let (ok, message, _) = job.finished().await;
        assert!(ok, "{message}");
        assert!(!sandbox.path("from/album").exists());
        assert_eq!(std::fs::read_to_string(sandbox.path("to/album/three.jpg")).unwrap(), "3");
        assert!(sandbox.path("to/album/inner/two.jpg").exists());

        // Into a folder that is not there
        let job = JobListener::default();
        let _handle = transfer(&files, &[sandbox.text("from/a.txt")], &sandbox.text("nowhere"), TransferMode::Copy, ConflictPolicy::Ask, &job).await;
        assert!(!job.finished().await.0);
    });
}

#[test]
fn search_by_name_below_a_folder() {
    let sandbox = Sandbox::start("search");
    std::fs::create_dir_all(sandbox.path("Documents/2026/taxes")).unwrap();
    std::fs::write(sandbox.path("Documents/Invoice March.pdf"), "").unwrap();
    std::fs::write(sandbox.path("Documents/2026/taxes/invoice-april.pdf"), "").unwrap();
    std::fs::write(sandbox.path("Documents/2026/notes.txt"), "").unwrap();
    local(async {
        let files = sandbox.connect().await;
        let results = FolderListener::default();
        let mut request = files.search_request();
        request.get().set_path(sandbox.text("Documents"));
        request.get().set_query("invoice");
        request.get().set_listener(capnp_rpc::new_client(results.clone()));
        let _subscription = request.send().promise.await.unwrap();
        until("the search's end", || results.0.borrow().done.is_some()).await;
        let found = results.0.borrow();
        assert_eq!(found.entries.keys().collect::<Vec<_>>(), ["Invoice March.pdf", "invoice-april.pdf"]);
        assert_eq!(found.entries["invoice-april.pdf"].location, sandbox.text("Documents/2026/taxes"));
    });
}

#[derive(Default)]
struct Trash {
    snapshot: bool,
    items: BTreeMap<String, (String, String)>, // id → (name, original path)
}

#[derive(Clone, Default)]
struct TrashListener(Rc<RefCell<Trash>>);

fn trashed(t: trashed_entry::Reader) -> (String, String, String) {
    (t.get_id().unwrap().to_string().unwrap(), seen(t.get_entry().unwrap()).name, t.get_original_path().unwrap().to_string().unwrap())
}

impl trash_listener::Server for TrashListener {
    async fn snapshot(self: Rc<Self>, params: trash_listener::SnapshotParams, _: trash_listener::SnapshotResults) -> Result<(), capnp::Error> {
        let mut trash = self.0.borrow_mut();
        for t in params.get()?.get_entries()?.iter() {
            let (id, name, original) = trashed(t);
            trash.items.insert(id, (name, original));
        }
        trash.snapshot = true;
        Ok(())
    }
    async fn changes(self: Rc<Self>, params: trash_listener::ChangesParams, _: trash_listener::ChangesResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let mut trash = self.0.borrow_mut();
        for t in params.get_added()?.iter() {
            let (id, name, original) = trashed(t);
            trash.items.insert(id, (name, original));
        }
        for id in params.get_removed()?.iter() {
            trash.items.remove(id?.to_str()?);
        }
        Ok(())
    }
}

impl TrashListener {
    /// Ours only: other drives' trashes may hold the user's own items
    fn ours(&self, sandbox: &Sandbox) -> Vec<(String, String, String)> {
        let home = sandbox.text("");
        let home = format!("{home}/");
        self.0.borrow().items.iter().filter(|(_, (_, o))| o.starts_with(&home)).map(|(id, (n, o))| (id.clone(), n.clone(), o.clone())).collect()
    }
}

#[test]
fn into_the_trash_and_back() {
    let sandbox = Sandbox::start("trash");
    std::fs::write(sandbox.path("Documents/old.txt"), "old").unwrap();
    std::fs::create_dir_all(sandbox.path("Documents/old folder")).unwrap();
    local(async {
        let files = sandbox.connect().await;
        let trash = TrashListener::default();
        let mut request = files.watch_trash_request();
        request.get().set_listener(capnp_rpc::new_client(trash.clone()));
        let _subscription = request.send().promise.await.unwrap();
        until("the trash's content", || trash.0.borrow().snapshot).await;
        assert!(trash.ours(&sandbox).is_empty());

        let job = JobListener::default();
        let mut request = files.trash_request();
        {
            let mut list = request.get().init_paths(2);
            list.set(0, sandbox.text("Documents/old.txt"));
            list.set(1, sandbox.text("Documents/old folder"));
        }
        request.get().set_listener(capnp_rpc::new_client(job.clone()));
        let _job = request.send().promise.await.unwrap();
        let (ok, message, _) = job.finished().await;
        assert!(ok, "{message}");
        assert_eq!(message, "2 items moved to the trash");
        assert!(!sandbox.path("Documents/old.txt").exists());
        // The home's own trash, not one of another drive
        assert!(sandbox.path(".local/share/Trash/files/old.txt").exists());

        until("the items in the trash", || trash.ours(&sandbox).len() == 2).await;
        let items = trash.ours(&sandbox);
        let (file_id, _, _) = items.iter().find(|(_, n, _)| n == "old.txt").unwrap().clone();
        let (folder_id, _, folder_original) = items.iter().find(|(_, n, _)| n == "old folder").unwrap().clone();
        assert_eq!(folder_original, sandbox.text("Documents/old folder"));

        let job = JobListener::default();
        let mut request = files.restore_request();
        request.get().init_ids(1).set(0, &file_id);
        request.get().set_listener(capnp_rpc::new_client(job.clone()));
        let _job = request.send().promise.await.unwrap();
        let (ok, _, created) = job.finished().await;
        assert!(ok);
        assert_eq!(created, [sandbox.text("Documents/old.txt")]);
        assert_eq!(std::fs::read_to_string(sandbox.path("Documents/old.txt")).unwrap(), "old");
        until("the restored item gone from the trash", || trash.ours(&sandbox).len() == 1).await;

        let job = JobListener::default();
        let mut request = files.purge_request();
        request.get().init_ids(1).set(0, &folder_id);
        request.get().set_listener(capnp_rpc::new_client(job.clone()));
        let _job = request.send().promise.await.unwrap();
        assert!(job.finished().await.0);
        until("the trash empty", || trash.ours(&sandbox).is_empty()).await;
        assert!(!sandbox.path(".local/share/Trash/files/old folder").exists());
    });
}

#[test]
fn a_client_that_goes_away_ends_its_watches() {
    let sandbox = Sandbox::start("goodbye");
    local(async {
        {
            let files = sandbox.connect().await;
            let (folder, _subscription) = watch(&files, &sandbox.text("Documents")).await;
            until("the first list", || folder.0.borrow().done.is_some()).await;
        }
        // The service lives on for the others
        tokio::time::sleep(Duration::from_millis(100)).await;
        let files = sandbox.connect().await;
        assert!(files.info_request().send().promise.await.is_ok());
    });
}

// --- Places and bookmarks ---

#[derive(Default)]
struct Sidebar {
    changes: usize,
    hidden: Vec<String>,
    bookmarks: Vec<(String, String, String)>, // id, name, path
}

#[derive(Clone, Default)]
struct PlacesListener(Rc<RefCell<Sidebar>>);

impl places_listener::Server for PlacesListener {
    async fn changed(self: Rc<Self>, params: places_listener::ChangedParams, _: places_listener::ChangedResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let mut sidebar = self.0.borrow_mut();
        sidebar.changes += 1;
        sidebar.hidden = params.get_places()?.iter().filter(|p| p.get_hidden()).map(|p| p.get_path().unwrap().to_string().unwrap()).collect();
        sidebar.bookmarks = params
            .get_bookmarks()?
            .iter()
            .map(|b| (b.get_id().unwrap().to_string().unwrap(), b.get_name().unwrap().to_string().unwrap(), b.get_path().unwrap().to_string().unwrap()))
            .collect();
        Ok(())
    }
}

impl PlacesListener {
    fn names(&self) -> Vec<String> {
        self.0.borrow().bookmarks.iter().map(|b| b.1.clone()).collect()
    }
    fn id(&self, name: &str) -> String {
        self.0.borrow().bookmarks.iter().find(|b| b.1 == name).map(|b| b.0.clone()).unwrap_or_default()
    }
}

#[test]
fn bookmarks_in_kdes_file_followed_live() {
    let sandbox = Sandbox::start("bookmarks");
    std::fs::create_dir_all(sandbox.path("Code/maia")).unwrap();
    std::fs::create_dir_all(sandbox.path("Photos")).unwrap();
    local(async {
        let files = sandbox.connect().await;
        let sidebar = PlacesListener::default();
        let mut request = files.watch_places_request();
        request.get().set_listener(capnp_rpc::new_client(sidebar.clone()));
        let _subscription = request.send().promise.await.unwrap();
        until("the first list", || sidebar.0.borrow().changes > 0).await;
        assert!(sidebar.names().is_empty());

        let add = |path: String, name: &str, before: String| {
            let mut request = files.add_bookmark_request();
            request.get().set_path(path.as_str());
            request.get().set_name(name);
            request.get().set_before(before.as_str());
            request.send().promise
        };
        let reply = add(sandbox.text("Code/maia"), "", String::new()).await.unwrap();
        assert!(reply.get().unwrap().get_result().unwrap().get_ok());
        until("the bookmark", || sidebar.names() == ["maia"]).await;
        add(sandbox.text("Photos"), "Zdjęcia", sidebar.id("maia")).await.unwrap();
        until("the second, first", || sidebar.names() == ["Zdjęcia", "maia"]).await;
        // In KDE's file, where Dolphin reads it
        let file = sandbox.path(".local/share/user-places.xbel");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("<title>Zdjęcia</title>") && text.contains("trash:/"), "{text}");
        // The same folder twice: refused
        let reply = add(sandbox.text("Photos"), "", String::new()).await.unwrap();
        assert!(!reply.get().unwrap().get_result().unwrap().get_ok());

        let mut request = files.rename_bookmark_request();
        request.get().set_id(sidebar.id("maia").as_str());
        request.get().set_name("Maia Shell");
        request.send().promise.await.unwrap();
        until("the new name", || sidebar.names() == ["Zdjęcia", "Maia Shell"]).await;

        let mut request = files.move_bookmark_request();
        request.get().set_id(sidebar.id("Zdjęcia").as_str());
        request.get().set_before("");
        request.send().promise.await.unwrap();
        until("the new order", || sidebar.names() == ["Maia Shell", "Zdjęcia"]).await;

        // A standard place is hidden, not removed
        let mut request = files.set_place_hidden_request();
        request.get().set_path(sandbox.text("Documents").as_str());
        request.get().set_hidden(true);
        let reply = request.send().promise.await.unwrap();
        assert!(reply.get().unwrap().get_result().unwrap().get_ok());
        until("Documents hidden", || sidebar.0.borrow().hidden == [sandbox.text("Documents")]).await;
        // Pinning it again shows it
        add(sandbox.text("Documents"), "", String::new()).await.unwrap();
        until("Documents shown", || sidebar.0.borrow().hidden.is_empty()).await;
        assert_eq!(sidebar.names(), ["Maia Shell", "Zdjęcia"]);

        // Dolphin changes the file: heard here
        let text = std::fs::read_to_string(&file).unwrap().replace("<title>Zdjęcia</title>", "<title>Photos from KDE</title>");
        let temporary = sandbox.path(".local/share/user-places.xbel.tmp");
        std::fs::write(&temporary, text).unwrap();
        std::fs::rename(&temporary, &file).unwrap();
        until("KDE's change", || sidebar.names() == ["Maia Shell", "Photos from KDE"]).await;

        let mut request = files.remove_bookmark_request();
        request.get().set_id(sidebar.id("Maia Shell").as_str());
        request.send().promise.await.unwrap();
        until("one left", || sidebar.names() == ["Photos from KDE"]).await;
    });
}
