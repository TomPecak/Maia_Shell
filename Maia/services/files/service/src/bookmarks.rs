//! The places of the sidebars and the user's bookmarks, in KDE's file of places
//! ($XDG_DATA_HOME/user-places.xbel, XBEL), the one Dolphin and KDE's file dialogs read too.
//!
//! The file holds both kinds; the service tells them apart:
//!   - standard places: the home folder and the XDG folders (Documents, Downloads…), entries KDE
//!     marks isSystemItem. They come from the system (user-dirs.dirs); the user can only hide one
//!     (IsHidden), never remove or rename it.
//!   - bookmarks: every other folder entry, the user's own: added, removed, renamed, ordered.
//!
//! The rest of the file (the trash, network and recent entries, devices, KDE's settings, entries
//! of another application: OnlyInApp) is KDE's: kept byte for byte.
//!
//! Every change reads the file again, changes only its own entries in the text (the other entries
//! keep their bytes) and replaces the file with a new one (Dolphin may write it at any time).
//! Blocking: called on blocking threads.

use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::entry::SpecialFolders;
use crate::files_capnp::PlaceKind;
use crate::system::percent_decode;

const KDE: &str = "http://www.kde.org";
const FREEDESKTOP: &str = "http://freedesktop.org";

/// A standard place as the clients see it
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub path: String,
    pub icon_name: String,
    pub kind: PlaceKind,
    pub hidden: bool,
}

/// One of the user's bookmarks
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bookmark {
    /// KDE's ID of the entry (its address when it has none)
    pub id: String,
    pub name: String,
    /// "file:///home/anna/Projekty", or another scheme ("sftp://…")
    pub uri: String,
    /// The local path; "" for other schemes
    pub path: String,
    pub icon_name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub places: Vec<Place>,
    pub bookmarks: Vec<Bookmark>,
}

/// An entry of the file and where its parts are in the text
#[derive(Clone, Debug)]
struct Item {
    /// The element, with its line (indentation before, line break after)
    range: Range<usize>,
    href: String,
    title: String,
    title_range: Option<Range<usize>>,
    icon: String,
    id: String,
    system: bool,
    hidden: bool,
    /// The text of <IsHidden> when there is one
    hidden_range: Option<Range<usize>>,
    /// Where an <IsHidden> goes: before KDE's </metadata>, or before </info>, or before </bookmark>
    hidden_insert: (usize, &'static str),
    only_in_app: bool,
}

struct Document {
    text: String,
    items: Vec<Item>,
    /// The line of </xbel>: new entries go before it
    end: usize,
}

fn line_start(text: &str, at: usize) -> usize {
    let before = &text[..at];
    match before.rfind('\n') {
        Some(i) if before[i + 1..].trim().is_empty() => i + 1,
        _ => at,
    }
}

fn line_end(text: &str, at: usize) -> usize {
    let after = &text[at..];
    match after.find('\n') {
        Some(i) if after[..i].trim().is_empty() => at + i + 1,
        _ => at,
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// "/home/a/x y" → "file:///home/a/x%20y" (KDE's form: UTF-8 bytes percent-encoded)
pub fn to_uri(path: &str) -> String {
    let mut out = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The local path of a file:// address
pub fn to_path(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let path = percent_decode(rest);
    Some(if path.len() > 1 { path.trim_end_matches('/').to_string() } else { path })
}

fn parse(text: String) -> Result<Document, String> {
    let (items, end) = {
        // KDE writes <!DOCTYPE xbel>
        let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
        let document =
            roxmltree::Document::parse_with_options(&text, options).map_err(|e| format!("user-places.xbel is not valid: {e}"))?;
        let root = document.root_element();
        if !root.has_tag_name("xbel") {
            return Err("user-places.xbel is not an XBEL file".into());
        }
        let mut items = Vec::new();
        for node in root.children().filter(|n| n.is_element()) {
            if !node.has_tag_name("bookmark") {
                continue; // <info> of the file, <separator> (devices): KDE's
            }
            let range = node.range();
            let mut item = Item {
                range: line_start(&text, range.start)..line_end(&text, range.end),
                href: node.attribute("href").unwrap_or("").to_string(),
                title: String::new(),
                title_range: None,
                icon: String::new(),
                id: String::new(),
                system: false,
                hidden: false,
                hidden_range: None,
                hidden_insert: (range.end - "</bookmark>".len(), "info"),
                only_in_app: false,
            };
            for child in node.children().filter(|n| n.is_element()) {
                if child.has_tag_name("title") {
                    item.title = child.text().unwrap_or("").to_string();
                    item.title_range = Some(child.range());
                } else if child.has_tag_name("info") {
                    item.hidden_insert = (child.range().end - "</info>".len(), "metadata");
                    for metadata in child.children().filter(|n| n.has_tag_name("metadata")) {
                        let owner = metadata.attribute("owner").unwrap_or("");
                        if owner == KDE {
                            item.hidden_insert = (metadata.range().end - "</metadata>".len(), "");
                        }
                        for value in metadata.children().filter(|n| n.is_element()) {
                            let text_of = || value.text().unwrap_or("").trim().to_string();
                            match (owner, value.tag_name().name()) {
                                (FREEDESKTOP, "icon") => item.icon = value.attribute("name").unwrap_or("").to_string(),
                                (KDE, "ID") => item.id = text_of(),
                                (KDE, "isSystemItem") => item.system = text_of() == "true",
                                (KDE, "IsHidden") => {
                                    item.hidden = text_of() == "true";
                                    item.hidden_range = Some(value.range());
                                }
                                (KDE, "OnlyInApp") => item.only_in_app = !text_of().is_empty(),
                                _ => {}
                            }
                        }
                    }
                }
            }
            items.push(item);
        }
        let end_tag = text.rfind("</xbel>").ok_or("user-places.xbel has no </xbel>")?;
        (items, line_start(&text, end_tag))
    };
    Ok(Document { text, items, end })
}

/// The file of places
pub fn file() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("user-places.xbel")
}

fn new_id(document: &Document) -> String {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut n = 0;
    loop {
        let id = format!("{seconds}/{n}");
        if !document.items.iter().any(|i| i.id == id) {
            return id;
        }
        n += 1;
    }
}

fn entry_xml(uri: &str, title: &str, icon: &str, id: &str, system: bool, hidden: bool) -> String {
    let mut kde = format!("    <ID>{}</ID>\n", escape(id));
    if system {
        kde.push_str("    <isSystemItem>true</isSystemItem>\n");
    }
    if hidden {
        kde.push_str("    <IsHidden>true</IsHidden>\n");
    }
    format!(
        " <bookmark href=\"{}\">\n  <title>{}</title>\n  <info>\n   <metadata owner=\"{FREEDESKTOP}\">\n    <bookmark:icon name=\"{}\"/>\n   </metadata>\n   <metadata owner=\"{KDE}\">\n{kde}   </metadata>\n  </info>\n </bookmark>\n",
        escape(uri),
        escape(title),
        escape(icon)
    )
}

/// A new file like the one KDE makes: the home folder, the XDG folders, the network, the trash
/// and the recent files, as system entries
fn new_document(special: &SpecialFolders) -> String {
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE xbel>\n<xbel xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\" xmlns:kdepriv=\"http://www.kde.org/kdepriv\" xmlns:mime=\"http://www.freedesktop.org/standards/shared-mime-info\">\n <info>\n  <metadata owner=\"http://www.kde.org\">\n   <kde_places_version>4</kde_places_version>\n   <withRecentlyUsed>true</withRecentlyUsed>\n  </metadata>\n </info>\n",
    );
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut n = 0;
    let mut add = |text: &mut String, uri: &str, title: &str, icon: &str| {
        text.push_str(&entry_xml(uri, title, icon, &format!("{seconds}/{n}"), true, false));
        n += 1;
    };
    for (path, _, icon) in special.places() {
        if path.is_dir() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            add(&mut text, &to_uri(&path.to_string_lossy()), &name, icon);
        }
    }
    add(&mut text, "remote:/", "Network", "folder-network");
    add(&mut text, "trash:/", "Trash", "user-trash");
    add(&mut text, "recentlyused:/files", "Recent Files", "document-open-recent");
    add(&mut text, "recentlyused:/locations", "Recent Locations", "folder-open-recent");
    text.push_str("</xbel>\n");
    text
}

fn read_document(path: &Path, special: &SpecialFolders) -> Result<Document, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => parse(new_document(special)),
        Err(error) => Err(format!("user-places.xbel cannot be read: {error}")),
    }
}

fn write_document(path: &Path, text: &str) -> Result<(), String> {
    // Never a file KDE could not read
    parse(text.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let temporary = path.with_extension(format!("xbel.maia-{}", std::process::id()));
    std::fs::write(&temporary, text).map_err(|e| format!("The places were not saved: {e}"))?;
    std::fs::rename(&temporary, path).map_err(|e| format!("The places were not saved: {e}"))
}

/// The places and the bookmarks, as the file and the system have them now
pub fn read(path: &Path, special: &SpecialFolders) -> State {
    let document = match read_document(path, special) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("maia-files-service: {error}");
            return State { places: standard_places(special, &[]), bookmarks: Vec::new() };
        }
    };
    state_of(&document, special)
}

fn standard_places(special: &SpecialFolders, items: &[Item]) -> Vec<Place> {
    special
        .places()
        .into_iter()
        .filter(|(path, _, _)| path.is_dir())
        .map(|(path, kind, icon)| {
            let path = path.to_string_lossy().into_owned();
            let hidden = items.iter().any(|i| i.hidden && to_path(&i.href).as_deref() == Some(path.as_str()));
            Place {
                name: Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into()),
                icon_name: icon.to_string(),
                kind,
                hidden,
                path,
            }
        })
        .collect()
}

fn is_standard(special: &SpecialFolders, path: &str) -> bool {
    special.icon(Path::new(path)).is_some()
}

fn state_of(document: &Document, special: &SpecialFolders) -> State {
    let mut bookmarks = Vec::new();
    for item in &document.items {
        if item.system || item.only_in_app || item.href.is_empty() || item.hidden {
            continue;
        }
        let path = to_path(&item.href).unwrap_or_default();
        // KDE's own entries of other kinds (trash:/, remote:/, recentlyused:/) are system items;
        // a folder that is a standard place is shown as one, not twice
        if !path.is_empty() && is_standard(special, &path) {
            continue;
        }
        if path.is_empty() && !item.href.contains("://") {
            continue;
        }
        bookmarks.push(Bookmark {
            id: if item.id.is_empty() { item.href.clone() } else { item.id.clone() },
            name: if item.title.is_empty() {
                Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| item.href.clone())
            } else {
                item.title.clone()
            },
            uri: item.href.clone(),
            path,
            icon_name: if item.icon.is_empty() || item.icon == "inode-directory" { "folder".into() } else { item.icon.clone() },
        });
    }
    State { places: standard_places(special, &document.items), bookmarks }
}

fn find<'a>(document: &'a Document, id: &str) -> Option<&'a Item> {
    document.items.iter().find(|i| (!i.id.is_empty() && i.id == id) || i.href == id)
}

/// Where an entry goes: before the entry `before` (an id), else after the last bookmark (or at the end)
fn insert_position(document: &Document, before: &str, special: &SpecialFolders) -> usize {
    if !before.is_empty() {
        if let Some(item) = find(document, before) {
            return item.range.start;
        }
    }
    let state = state_of(document, special);
    state
        .bookmarks
        .last()
        .and_then(|b| find(document, &b.id))
        .map(|item| item.range.end)
        .unwrap_or(document.end)
}

/// A folder (or another address) as a bookmark, before `before` ("" at the end of the bookmarks)
pub fn add(file: &Path, special: &SpecialFolders, path: &str, name: &str, before: &str) -> Result<(), String> {
    let document = read_document(file, special)?;
    let path = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    if !path.starts_with('/') {
        return Err(format!("“{path}” is not a folder"));
    }
    if !Path::new(path).is_dir() {
        return Err(format!("“{path}” is not a folder"));
    }
    if is_standard(special, path) {
        // A standard place is not a bookmark: pinning a hidden one shows it again
        return set_place_hidden(file, special, path, false);
    }
    let uri = to_uri(path);
    if let Some(existing) = document.items.iter().find(|i| to_path(&i.href).as_deref() == Some(path) && !i.only_in_app) {
        if !existing.hidden {
            return Err(format!("“{}” is in Quick access already", Path::new(path).file_name().unwrap_or_default().to_string_lossy()));
        }
        // Hidden by KDE: shown again
        return set_hidden_of(file, &document, existing, false);
    }
    let name = if name.trim().is_empty() {
        Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string())
    } else {
        name.trim().to_string()
    };
    let at = insert_position(&document, before, special);
    let mut text = document.text.clone();
    text.insert_str(at, &entry_xml(&uri, &name, "folder", &new_id(&document), false, false));
    write_document(file, &text)
}

pub fn remove(file: &Path, special: &SpecialFolders, id: &str) -> Result<(), String> {
    let document = read_document(file, special)?;
    let item = find(&document, id).ok_or("This bookmark is not there any more")?;
    if item.system {
        return Err("A standard place can only be hidden".into());
    }
    let mut text = document.text.clone();
    text.replace_range(item.range.clone(), "");
    write_document(file, &text)
}

pub fn rename(file: &Path, special: &SpecialFolders, id: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A name is needed".into());
    }
    let document = read_document(file, special)?;
    let item = find(&document, id).ok_or("This bookmark is not there any more")?;
    if item.system {
        return Err("A standard place keeps its name".into());
    }
    let mut text = document.text.clone();
    match &item.title_range {
        Some(range) => text.replace_range(range.clone(), &format!("<title>{}</title>", escape(name))),
        None => {
            let open = document.text[item.range.clone()].find('>').map(|i| item.range.start + i + 1).ok_or("A broken entry")?;
            text.insert_str(open, &format!("\n  <title>{}</title>", escape(name)));
        }
    }
    write_document(file, &text)
}

/// Moves a bookmark before another one ("" to the end of the bookmarks)
pub fn move_before(file: &Path, special: &SpecialFolders, id: &str, before: &str) -> Result<(), String> {
    let document = read_document(file, special)?;
    let item = find(&document, id).ok_or("This bookmark is not there any more")?.clone();
    if item.system {
        return Err("A standard place keeps its place".into());
    }
    if before == id {
        return Ok(());
    }
    let entry = document.text[item.range.clone()].to_string();
    let mut text = document.text.clone();
    text.replace_range(item.range.clone(), "");
    let rest = parse(text)?;
    let at = insert_position(&rest, before, special);
    let mut text = rest.text;
    text.insert_str(at, &entry);
    write_document(file, &text)
}

fn set_hidden_of(file: &Path, document: &Document, item: &Item, hidden: bool) -> Result<(), String> {
    if item.hidden == hidden {
        return Ok(());
    }
    let value = if hidden { "true" } else { "false" };
    let mut text = document.text.clone();
    match &item.hidden_range {
        Some(range) => text.replace_range(range.clone(), &format!("<IsHidden>{value}</IsHidden>")),
        None => {
            let (at, missing) = item.hidden_insert;
            let insert = match missing {
                "" => format!(" <IsHidden>{value}</IsHidden>\n   "),
                "metadata" => format!(" <metadata owner=\"{KDE}\">\n    <IsHidden>{value}</IsHidden>\n   </metadata>\n  "),
                _ => format!(" <info>\n   <metadata owner=\"{KDE}\">\n    <IsHidden>{value}</IsHidden>\n   </metadata>\n  </info>\n "),
            };
            text.insert_str(at, &insert);
        }
    }
    write_document(file, &text)
}

/// Hides a standard place from the sidebars, or shows it again
pub fn set_place_hidden(file: &Path, special: &SpecialFolders, path: &str, hidden: bool) -> Result<(), String> {
    let path = if path.len() > 1 { path.trim_end_matches('/') } else { path };
    if !is_standard(special, path) {
        return Err(format!("“{path}” is not a standard place"));
    }
    let document = read_document(file, special)?;
    match document.items.iter().find(|i| to_path(&i.href).as_deref() == Some(path)) {
        Some(item) => set_hidden_of(file, &document, item, hidden),
        None if !hidden => Ok(()),
        None => {
            // Not in the file (KDE never listed it): a system entry that is hidden
            let icon = special.icon(Path::new(path)).unwrap_or("folder");
            let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut text = document.text.clone();
            text.insert_str(document.end, &entry_xml(&to_uri(path), &name, icon, &new_id(&document), true, true));
            write_document(file, &text)
        }
    }
}

// --- Followed live ---

/// Changes of the file are gathered for this long (KDE writes it through a temporary file)
const SETTLE: std::time::Duration = std::time::Duration::from_millis(150);

fn write_places(places: &[Place], mut list: capnp::struct_list::Builder<crate::files_capnp::place::Owned>) {
    for (i, p) in places.iter().enumerate() {
        let mut b = list.reborrow().get(i as u32);
        b.set_name(&p.name);
        b.set_path(&p.path);
        b.set_icon_name(&p.icon_name);
        b.set_kind(p.kind);
        b.set_hidden(p.hidden);
    }
}

fn write_bookmarks(bookmarks: &[Bookmark], mut list: capnp::struct_list::Builder<crate::files_capnp::bookmark::Owned>) {
    for (i, m) in bookmarks.iter().enumerate() {
        let mut b = list.reborrow().get(i as u32);
        b.set_id(&m.id);
        b.set_name(&m.name);
        b.set_uri(&m.uri);
        b.set_path(&m.path);
        b.set_icon_name(&m.icon_name);
    }
}

/// The places and the bookmarks to `listener`, then again after every change of the file, while
/// the client keeps the subscription
pub fn watch(listener: crate::files_capnp::places_listener::Client, context: std::sync::Arc<crate::Context>,
             cancel: std::sync::Arc<crate::subscription::Cancel>) {
    use notify::{RecursiveMode, Watcher};
    tokio::task::spawn_local(async move {
        let path = file();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        let name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event {
                if event.paths.iter().any(|p| p.file_name() == Some(name.as_os_str())) {
                    let _ = tx.send(());
                }
            }
        })
        .ok();
        if let (Some(watcher), Some(dir)) = (watcher.as_mut(), path.parent()) {
            let _ = std::fs::create_dir_all(dir);
            let _ = watcher.watch(dir, RecursiveMode::NonRecursive);
        }
        let read_now = |context: std::sync::Arc<crate::Context>, path: PathBuf| async move {
            tokio::task::spawn_blocking(move || read(&path, &context.special)).await.unwrap_or_default()
        };
        let mut last: Option<State> = None;
        loop {
            let state = read_now(context.clone(), path.clone()).await;
            if last.as_ref() != Some(&state) {
                let mut request = listener.changed_request();
                write_places(&state.places, request.get().init_places(state.places.len() as u32));
                write_bookmarks(&state.bookmarks, request.get().init_bookmarks(state.bookmarks.len() as u32));
                if request.send().promise.await.is_err() {
                    return;
                }
                last = Some(state);
            }
            tokio::select! {
                _ = cancel.cancelled() => return,
                event = rx.recv() => if event.is_none() { return },
            }
            tokio::time::sleep(SETTLE).await;
            while rx.try_recv().is_ok() {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const KDE_FILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE xbel>
<xbel xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks" xmlns:kdepriv="http://www.kde.org/kdepriv" xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info">
 <info>
  <metadata owner="http://www.kde.org">
   <kde_places_version>4</kde_places_version>
  </metadata>
 </info>
 <bookmark href="file://HOME">
  <title>Home</title>
  <info>
   <metadata owner="http://freedesktop.org">
    <bookmark:icon name="user-home"/>
   </metadata>
   <metadata owner="http://www.kde.org">
    <ID>1/0</ID>
    <isSystemItem>true</isSystemItem>
   </metadata>
  </info>
 </bookmark>
 <bookmark href="file://HOME/Apps">
  <title>Apps</title>
  <info>
   <metadata owner="http://freedesktop.org">
    <bookmark:icon name="inode-directory"/>
   </metadata>
   <metadata owner="http://www.kde.org">
    <ID>2/0</ID>
   </metadata>
  </info>
 </bookmark>
 <bookmark href="trash:/">
  <title>Trash</title>
  <info>
   <metadata owner="http://www.kde.org">
    <ID>1/9</ID>
    <isSystemItem>true</isSystemItem>
   </metadata>
  </info>
 </bookmark>
 <bookmark href="file://HOME/Projekty%20Maia">
  <title>Projekty Maia</title>
  <info>
   <metadata owner="http://www.kde.org">
    <ID>2/1</ID>
   </metadata>
  </info>
 </bookmark>
 <separator>
  <info>
   <metadata owner="http://www.kde.org">
    <UDI>/org/freedesktop/UDisks2/block_devices/sda1</UDI>
   </metadata>
  </info>
 </separator>
</xbel>
"#;

    struct Home {
        root: PathBuf,
        file: PathBuf,
    }

    impl Home {
        fn new(name: &str) -> Home {
            let root = std::env::temp_dir().join(format!("maia-files-bookmarks-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for dir in ["Apps", "Projekty Maia", "Code", "Zdjęcia"] {
                std::fs::create_dir_all(root.join(dir)).unwrap();
            }
            let file = root.join("user-places.xbel");
            std::fs::write(&file, KDE_FILE.replace("HOME", &root.to_string_lossy())).unwrap();
            Home { root, file }
        }

        fn path(&self, name: &str) -> String {
            self.root.join(name).to_string_lossy().into_owned()
        }

        fn text(&self) -> String {
            std::fs::read_to_string(&self.file).unwrap()
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn special() -> SpecialFolders {
        SpecialFolders::new()
    }

    fn names(home: &Home) -> Vec<String> {
        read(&home.file, &special()).bookmarks.into_iter().map(|b| b.name).collect()
    }

    #[test]
    fn kdes_file_is_read_in_two_kinds() {
        let home = Home::new("read");
        let state = read(&home.file, &special());
        // System entries (the home, the trash) are not bookmarks; the user's ones are, in order
        assert_eq!(names(&home), ["Apps", "Projekty Maia"]);
        let maia = &state.bookmarks[1];
        assert_eq!((maia.id.as_str(), maia.path.as_str(), maia.icon_name.as_str()), ("2/1", home.path("Projekty Maia").as_str(), "folder"));
        assert_eq!(maia.uri, to_uri(&home.path("Projekty Maia")));
    }

    #[test]
    fn adding_keeps_the_rest_byte_for_byte() {
        let home = Home::new("add");
        let before = home.text();
        add(&home.file, &special(), &home.path("Code"), "", "").unwrap();
        assert_eq!(names(&home), ["Apps", "Projekty Maia", "Code"]);
        let after = home.text();
        // The new entry after the last bookmark; KDE's separator (a device) and the rest untouched
        assert_eq!(after.replace(&entry_block(&after, "Code"), ""), before);
        add(&home.file, &special(), &home.path("Zdjęcia"), "Photos", "2/0").unwrap();
        assert_eq!(names(&home), ["Photos", "Apps", "Projekty Maia", "Code"]);
        assert!(home.text().contains(&to_uri(&home.path("Zdjęcia"))));
        assert!(add(&home.file, &special(), &home.path("Code"), "", "").unwrap_err().contains("already"));
        assert!(add(&home.file, &special(), &home.path("nothing"), "", "").is_err());
    }

    /// The text of the entry titled `title` (with its lines)
    fn entry_block(text: &str, title: &str) -> String {
        let document = parse(text.to_string()).unwrap();
        let item = document.items.iter().find(|i| i.title == title).unwrap();
        text[item.range.clone()].to_string()
    }

    #[test]
    fn rename_move_remove() {
        let home = Home::new("edit");
        rename(&home.file, &special(), "2/0", "My <apps> & more").unwrap();
        assert_eq!(names(&home), ["My <apps> & more", "Projekty Maia"]);
        assert!(home.text().contains("<title>My &lt;apps&gt; &amp; more</title>"));
        move_before(&home.file, &special(), "2/1", "2/0").unwrap();
        assert_eq!(names(&home), ["Projekty Maia", "My <apps> & more"]);
        move_before(&home.file, &special(), "2/1", "").unwrap();
        assert_eq!(names(&home), ["My <apps> & more", "Projekty Maia"]);
        remove(&home.file, &special(), "2/0").unwrap();
        assert_eq!(names(&home), ["Projekty Maia"]);
        // KDE's own entries cannot be removed or renamed here
        assert!(remove(&home.file, &special(), "1/9").is_err());
        assert!(rename(&home.file, &special(), "1/0", "x").is_err());
        assert!(home.text().contains("<UDI>/org/freedesktop/UDisks2/block_devices/sda1</UDI>"));
        assert!(home.text().contains("trash:/"));
    }

    #[test]
    fn hidden_entries() {
        let home = Home::new("hidden");
        let mut text = home.text();
        // KDE hides an entry: it is not a bookmark while hidden; pinning it shows it again
        text = text.replace("<ID>2/0</ID>", "<ID>2/0</ID>\n    <IsHidden>true</IsHidden>");
        std::fs::write(&home.file, text).unwrap();
        assert_eq!(names(&home), ["Projekty Maia"]);
        add(&home.file, &special(), &home.path("Apps"), "", "").unwrap();
        assert_eq!(names(&home), ["Apps", "Projekty Maia"]);
        assert!(home.text().contains("<IsHidden>false</IsHidden>"));
    }

    #[test]
    fn a_new_file_like_kdes() {
        let home = Home::new("new");
        std::fs::remove_file(&home.file).unwrap();
        assert!(read(&home.file, &special()).bookmarks.is_empty());
        add(&home.file, &special(), &home.path("Code"), "", "").unwrap();
        let text = home.text();
        assert!(text.contains("<kde_places_version>4</kde_places_version>"));
        assert!(text.contains("trash:/") && text.contains("remote:/"));
        assert_eq!(names(&home), ["Code"]);
        // A broken file is never written
        std::fs::write(&home.file, "<xbel><bookmark").unwrap();
        assert!(add(&home.file, &special(), &home.path("Apps"), "", "").is_err());
        assert_eq!(home.text(), "<xbel><bookmark");
    }

    #[test]
    fn addresses() {
        assert_eq!(to_uri("/home/a/Zdjęcia i filmy"), "file:///home/a/Zdj%C4%99cia%20i%20filmy");
        assert_eq!(to_path("file:///home/a/Zdj%C4%99cia%20i%20filmy/").as_deref(), Some("/home/a/Zdjęcia i filmy"));
        assert_eq!(to_path("file:///").as_deref(), Some("/"));
        assert_eq!(to_path("trash:/"), None);
    }
}

#[cfg(test)]
mod real_file {
    use super::*;

    /// MAIA_XBEL_CHECK=<a copy of a real user-places.xbel>: it reads, and adding and removing a
    /// bookmark gives the same file back
    #[test]
    fn a_copy_of_a_real_file() {
        let Some(path) = std::env::var_os("MAIA_XBEL_CHECK").map(PathBuf::from) else { return };
        let special = SpecialFolders::new();
        let before = std::fs::read_to_string(&path).unwrap();
        let state = read(&path, &special);
        for b in &state.bookmarks {
            println!("bookmark {:<14} {:<30} {}", b.id, b.name, b.path);
        }
        for p in &state.places {
            println!("place {:?} {} hidden={}", p.kind, p.path, p.hidden);
        }
        let dir = std::env::temp_dir();
        add(&path, &special, &dir.to_string_lossy(), "Temporary", "").unwrap();
        let added = read(&path, &special);
        let id = added.bookmarks.iter().find(|b| b.name == "Temporary").unwrap().id.clone();
        remove(&path, &special, &id).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }
}
