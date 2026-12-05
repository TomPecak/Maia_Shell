//! The autostart of the session, as the XDG Autostart Specification has it: the .desktop files of
//! $XDG_CONFIG_HOME/autostart (the user's) and of $XDG_CONFIG_DIRS/*/autostart (the system's,
//! /etc/xdg/autostart), a file of a more important directory hiding the files of the same name in
//! the others. An entry starts at login when it is not Hidden, not turned off by
//! X-GNOME-Autostart-enabled=false, meant for this desktop (OnlyShowIn/NotShowIn against
//! XDG_CURRENT_DESKTOP) and its TryExec program is installed; the ones Maia starts itself as parts
//! of the session (session.toml, kind "kde-service") are left to it.
//!
//! Changes (on or off, an application added, an entry removed) are written to the user's
//! directory only, so that other desktops read the same choices: a system entry is turned off by a
//! copy of it with Hidden=true. The functions here read and write files: they run on blocking
//! threads (autostart_rpc.rs).

use std::path::{Path, PathBuf};
use std::time::Duration;

use maia_desktop::DesktopEntry;

use crate::procs::{self, Environment};

/// GNOME's key: an entry turned off without being hidden
const ENABLED_KEY: &str = "X-GNOME-Autostart-enabled";
/// GNOME's key: seconds to wait after the login
const DELAY_KEY: &str = "X-GNOME-Autostart-Delay";
/// The longest wait an entry may ask for
const MAX_DELAY: Duration = Duration::from_secs(60);
/// KDE's key: "<rc file>:<group>:<key>:<default>", the entry starts only while that setting of its
/// program is true (baloo_file: "baloofilerc:Basic Settings:Indexing-Enabled:true")
const KDE_CONDITION_KEY: &str = "X-KDE-autostart-condition";

/// Where the entries are, and what decides whether they start here
#[derive(Clone, Debug)]
pub struct Dirs {
    /// $XDG_CONFIG_HOME/autostart: where changes are written
    pub user: PathBuf,
    /// $XDG_CONFIG_DIRS/*/autostart, the first one the most important
    pub system: Vec<PathBuf>,
    /// $XDG_DATA_HOME and $XDG_DATA_DIRS: applications/ has the entries addApplication copies
    pub data: Vec<PathBuf>,
    /// XDG_CURRENT_DESKTOP
    pub desktops: Vec<String>,
    pub languages: Vec<String>,
    /// PATH, for TryExec
    pub path: Option<String>,
}

impl Dirs {
    /// From the session's environment
    pub fn from_env(env: &Environment) -> Dirs {
        let get = |name: &str| env.get(name).filter(|v| !v.is_empty()).cloned();
        let home = get("HOME").unwrap_or_else(|| "/".into());
        let config_home = get("XDG_CONFIG_HOME").unwrap_or_else(|| format!("{home}/.config"));
        let config_dirs = get("XDG_CONFIG_DIRS").unwrap_or_else(|| "/etc/xdg".into());
        let data_home = get("XDG_DATA_HOME").unwrap_or_else(|| format!("{home}/.local/share"));
        let data_dirs = get("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let split = |value: &str| value.split(':').filter(|d| !d.is_empty()).map(PathBuf::from).collect::<Vec<_>>();
        let mut data = vec![PathBuf::from(data_home)];
        for dir in split(&data_dirs) {
            if !data.contains(&dir) {
                data.push(dir);
            }
        }
        Dirs {
            user: PathBuf::from(config_home).join("autostart"),
            system: split(&config_dirs).into_iter().map(|d| d.join("autostart")).collect(),
            data,
            desktops: get("XDG_CURRENT_DESKTOP").unwrap_or_default().split(':').filter(|d| !d.is_empty()).map(str::to_string).collect(),
            languages: maia_mime::languages(),
            path: get("PATH"),
        }
    }

    /// The directories to follow: the user's and the system's (the ones missing through their parent)
    pub fn all(&self) -> Vec<PathBuf> {
        std::iter::once(self.user.clone()).chain(self.system.iter().cloned()).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Only in a system directory
    System,
    /// Only in the user's directory
    User,
    /// A system entry, overridden by the user's copy (e.g. turned off)
    Changed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The file name: "xdg-user-dirs.desktop"
    pub id: String,
    pub name: String,
    pub comment: String,
    pub icon: String,
    /// Exec= as written
    pub exec: String,
    pub origin: Origin,
    /// Starts at the next login
    pub enabled: bool,
    /// Meant for this desktop and its TryExec program installed
    pub applies_here: bool,
    /// Maia starts it itself (session.toml)
    pub part_of_session: bool,
    /// Terminal=true: not started (no terminal at login)
    pub terminal: bool,
    /// X-KDE-autostart-condition: its program's own setting lets it start
    pub condition: bool,
    /// A background service (a daemon, a helper), not an application (background_service())
    pub background: bool,
    /// The program and its arguments, the field codes for files left out
    pub command: Vec<String>,
    /// Path=
    pub working_directory: String,
    /// X-GNOME-Autostart-Delay
    pub delay: Duration,
}

impl Entry {
    /// Started at the login of this session
    pub fn starts(&self) -> bool {
        self.enabled && self.applies_here && self.condition && !self.part_of_session && !self.terminal && !self.command.is_empty()
    }
}

/// The files of a directory: (id, path), the *.desktop ones
fn files_of(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    read.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.ends_with(".desktop") && e.path().is_file()).then_some((name, e.path()))
        })
        .collect()
}

/// A file that only hides an entry, without the rest of it ("[Desktop Entry]\nHidden=true", as
/// some programs write it)
fn hides(text: &str) -> bool {
    let mut in_group = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
        } else if in_group && line.replace(' ', "") == "Hidden=true" {
            return true;
        }
    }
    false
}

/// Every entry, sorted by name. `part_of_session`: the file names (without .desktop) Maia starts
/// itself.
pub fn scan(dirs: &Dirs, part_of_session: &[String]) -> Vec<Entry> {
    // id → (the user's file, the most important system file)
    let mut found: std::collections::BTreeMap<String, (Option<PathBuf>, Option<PathBuf>)> = Default::default();
    for (id, path) in files_of(&dirs.user) {
        found.entry(id).or_default().0 = Some(path);
    }
    for dir in &dirs.system {
        for (id, path) in files_of(dir) {
            let slot = found.entry(id).or_default();
            if slot.1.is_none() {
                slot.1 = Some(path);
            }
        }
    }

    let mut entries = Vec::new();
    for (id, (user, system)) in found {
        let read = |path: &Option<PathBuf>| path.as_ref().and_then(|p| std::fs::read_to_string(p).ok().map(|t| (p.clone(), t)));
        let parse = |(path, text): &(PathBuf, String)| maia_desktop::parse(&id, &path.to_string_lossy(), text, &dirs.languages);
        let user_text = read(&user);
        let system_text = read(&system);
        let origin = match (&user, &system) {
            (Some(_), Some(_)) => Origin::Changed,
            (Some(_), None) => Origin::User,
            _ => Origin::System,
        };
        // The user's file decides; one that only hides the entry takes the rest from the system's
        let (entry, hidden_by_user) = match (user_text.as_ref().and_then(parse), &user_text) {
            (Some(entry), _) => (entry, false),
            (None, Some((_, text))) if hides(text) => match system_text.as_ref().and_then(parse) {
                Some(entry) => (entry, true),
                None => continue,
            },
            (None, Some(_)) => continue,
            (None, None) => match system_text.as_ref().and_then(parse) {
                Some(entry) => (entry, false),
                None => continue,
            },
        };
        entries.push(entry_of(dirs, id, entry, origin, hidden_by_user, part_of_session));
    }
    entries.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    entries
}

fn entry_of(dirs: &Dirs, id: String, desktop: DesktopEntry, origin: Origin, hidden_by_user: bool, part_of_session: &[String]) -> Entry {
    let turned_off = desktop.extra.get(ENABLED_KEY).is_some_and(|v| v.trim() == "false");
    let installed = desktop.try_exec.is_empty() || procs::find_program(&desktop.try_exec, dirs.path.as_deref()).is_some();
    let stem = id.strip_suffix(".desktop").unwrap_or(&id);
    let delay = desktop
        .extra
        .get(DELAY_KEY)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|s| Duration::from_secs(s).min(MAX_DELAY))
        .unwrap_or_default();
    let name = if desktop.name.is_empty() { stem.to_string() } else { desktop.name.clone() };
    Entry {
        command: maia_desktop::command_without_files(&desktop),
        name,
        comment: desktop.comment.clone(),
        icon: desktop.icon.clone(),
        exec: desktop.exec.clone(),
        origin,
        enabled: !desktop.hidden && !hidden_by_user && !turned_off,
        applies_here: desktop.shown_in(&dirs.desktops) && installed,
        part_of_session: part_of_session.iter().any(|p| p == stem),
        terminal: desktop.terminal,
        condition: desktop.extra.get(KDE_CONDITION_KEY).is_none_or(|c| kde_condition(dirs, c)),
        background: background_service(dirs, &id, &desktop, origin),
        working_directory: desktop.path.clone(),
        delay,
        id,
    }
}

/// A background service, not an application: NoDisplay=true (how daemons and helpers mark their
/// entries: "not for menus"), or an entry of the system's with no application of the menus behind
/// it (kup-daemon). The user's own entries are applications (added here, or by Discord, Nextcloud).
fn background_service(dirs: &Dirs, id: &str, desktop: &DesktopEntry, origin: Origin) -> bool {
    if desktop.no_display {
        return true;
    }
    if origin == Origin::User {
        return false;
    }
    let menu_application = application_file(dirs, id)
        .and_then(|path| std::fs::read_to_string(&path).ok().map(|text| (path, text)))
        .and_then(|(path, text)| maia_desktop::parse(id, &path.to_string_lossy(), &text, &[]))
        .is_some_and(|app| !app.no_display);
    !menu_application
}

/// A setting of KConfig ("baloofilerc:Basic Settings:Indexing-Enabled:true"): the user's file before
/// the system's, the default when neither has it
fn kde_condition(dirs: &Dirs, condition: &str) -> bool {
    let parts: Vec<&str> = condition.split(':').collect();
    let [file, group, key, default] = parts[..] else { return true };
    let is_true = |value: &str| matches!(value.trim().to_lowercase().as_str(), "true" | "on" | "yes" | "1");
    let config_dirs = std::iter::once(&dirs.user).chain(dirs.system.iter()).filter_map(|d| d.parent());
    for dir in config_dirs {
        let Ok(text) = std::fs::read_to_string(dir.join(file)) else { continue };
        if let Some(value) = kconfig_value(&text, group, key) {
            return is_true(&value);
        }
    }
    is_true(default)
}

/// key=value of [group] in a KConfig file (key[$e] and other flags read as the key)
fn kconfig_value(text: &str, group: &str, key: &str) -> Option<String> {
    let header = format!("[{group}]");
    let mut in_group = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_group = line == header;
        } else if in_group {
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim();
                let k = k.split_once('[').map_or(k, |(name, _)| name);
                if k == key {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

// --- Changes (the user's directory only) ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotFound,
    NotAllowed,
    Failed,
}

pub type Change<T> = Result<T, (Refusal, String)>;

fn failed(error: impl std::fmt::Display) -> (Refusal, String) {
    (Refusal::Failed, error.to_string())
}

/// `text` with `key` set to `value` in its [Desktop Entry] group (added after the group's first
/// line when missing); a file without the group gets one
pub fn set_key(text: &str, key: &str, value: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_group = false;
    let mut group_at = None;
    let mut done = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_group = trimmed == "[Desktop Entry]";
            if in_group && group_at.is_none() {
                group_at = Some(out.len());
            }
        } else if in_group && !done {
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim_end() == key {
                    out.push(format!("{key}={value}"));
                    done = true;
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    if !done {
        match group_at {
            Some(at) => out.insert(at + 1, format!("{key}={value}")),
            None => {
                out.insert(0, format!("{key}={value}"));
                out.insert(0, "[Desktop Entry]".to_string());
            }
        }
    }
    out.join("\n") + "\n"
}

/// Written whole through a temporary file: never half an entry after a crash
fn write(path: &Path, text: &str) -> Change<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    let temporary = path.with_extension("desktop.new");
    std::fs::write(&temporary, text).map_err(failed)?;
    std::fs::rename(&temporary, path).map_err(failed)
}

fn find<'a>(entries: &'a [Entry], id: &str) -> Change<&'a Entry> {
    entries.iter().find(|e| e.id == id).ok_or_else(|| (Refusal::NotFound, format!("no autostart entry {id}")))
}

/// The file an entry is read from now: the user's, else the most important system one
fn source_of(dirs: &Dirs, id: &str) -> Option<PathBuf> {
    std::iter::once(dirs.user.join(id)).chain(dirs.system.iter().map(|d| d.join(id))).find(|p| p.is_file())
}

/// On or off from the next login
pub fn set_enabled(dirs: &Dirs, entries: &[Entry], id: &str, enabled: bool) -> Change<()> {
    let entry = find(entries, id)?;
    if entry.part_of_session {
        return Err((Refusal::NotAllowed, format!("{id} is a part of the Maia session")));
    }
    let user = dirs.user.join(id);
    let mut text = if user.is_file() {
        let own = std::fs::read_to_string(&user).map_err(failed)?;
        // A file that only hides a system entry: the system's entry with the change instead
        if maia_desktop::parse(id, "", &own, &[]).is_none() {
            let system = dirs.system.iter().map(|d| d.join(id)).find(|p| p.is_file());
            match system {
                Some(path) if enabled => {
                    // Nothing of the user's own: the system's entry as it is
                    std::fs::remove_file(&user).map_err(failed)?;
                    let text = std::fs::read_to_string(&path).map_err(failed)?;
                    if !text.contains(&format!("{ENABLED_KEY}=false")) {
                        return Ok(());
                    }
                    text
                }
                Some(path) => std::fs::read_to_string(&path).map_err(failed)?,
                None => own,
            }
        } else {
            own
        }
    } else {
        let source = source_of(dirs, id).ok_or_else(|| (Refusal::NotFound, format!("no file for {id}")))?;
        std::fs::read_to_string(source).map_err(failed)?
    };
    text = set_key(&text, "Hidden", if enabled { "false" } else { "true" });
    if enabled && text.lines().any(|l| l.trim().replace(' ', "") == format!("{ENABLED_KEY}=false")) {
        text = set_key(&text, ENABLED_KEY, "true");
    }
    write(&user, &text)
}

/// The desktop file of an application ("org.kde.kate.desktop": applications/org.kde.kate.desktop,
/// or applications/org/kde/kate.desktop as the specification maps subdirectories)
pub fn application_file(dirs: &Dirs, application: &str) -> Option<PathBuf> {
    if !application.ends_with(".desktop") || application.contains('/') {
        return None;
    }
    for data in &dirs.data {
        let applications = data.join("applications");
        let direct = applications.join(application);
        if direct.is_file() {
            return Some(direct);
        }
        // "a-b-c.desktop" as a/b-c.desktop, a/b/c.desktop, …
        let stem = &application[..application.len() - ".desktop".len()];
        let dashes: Vec<usize> = stem.match_indices('-').map(|(i, _)| i).collect();
        for count in 1..=dashes.len() {
            for chosen in combinations(&dashes, count) {
                let mut path = stem.to_string();
                for &at in &chosen {
                    path.replace_range(at..at + 1, "/");
                }
                let candidate = applications.join(format!("{path}.desktop"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

/// The ways to choose `count` of `items`, in order (few: the dashes of a name)
fn combinations(items: &[usize], count: usize) -> Vec<Vec<usize>> {
    if count == 0 {
        return vec![Vec::new()];
    }
    let mut out = Vec::new();
    for (i, &item) in items.iter().enumerate() {
        for mut rest in combinations(&items[i + 1..], count - 1) {
            rest.insert(0, item);
            out.push(rest);
        }
    }
    out
}

/// An application to start at login: its entry copied to the user's directory (already there:
/// turned on). The new entry's id.
pub fn add_application(dirs: &Dirs, entries: &[Entry], application: &str) -> Change<String> {
    if let Some(entry) = entries.iter().find(|e| e.id == application) {
        if !entry.enabled {
            set_enabled(dirs, entries, application, true)?;
        }
        return Ok(application.to_string());
    }
    let source = application_file(dirs, application).ok_or_else(|| (Refusal::NotFound, format!("{application} is not installed")))?;
    let text = std::fs::read_to_string(&source).map_err(failed)?;
    if maia_desktop::parse(application, "", &text, &[]).is_none() {
        return Err((Refusal::NotFound, format!("{application} is not an application")));
    }
    // An application hidden from menus still starts at login
    let text = set_key(&text, "Hidden", "false");
    write(&dirs.user.join(application), &text)?;
    Ok(application.to_string())
}

/// An entry of the user's own is deleted; a system entry is only turned off (set_enabled)
pub fn remove(dirs: &Dirs, entries: &[Entry], id: &str) -> Change<()> {
    let entry = find(entries, id)?;
    if entry.origin != Origin::User {
        return Err((Refusal::NotAllowed, format!("{id} is the system's: it can only be turned off")));
    }
    std::fs::remove_file(dirs.user.join(id)).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let root = std::env::temp_dir().join(format!("maia-autostart-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Tree(root)
        }

        fn dirs(&self) -> Dirs {
            Dirs {
                user: self.0.join("config/autostart"),
                system: vec![self.0.join("xdg/autostart"), self.0.join("xdg2/autostart")],
                data: vec![self.0.join("data")],
                desktops: vec!["KDE".into()],
                languages: vec!["pl".into()],
                path: Some(self.0.join("bin").display().to_string()),
            }
        }

        fn file(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn read(&self, path: &str) -> String {
            std::fs::read_to_string(self.0.join(path)).unwrap_or_default()
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn app(name: &str, extra: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName={name}\nName[pl]={name} (pl)\nExec={} --flag %U\n{extra}", name.to_lowercase())
    }

    fn by_id<'a>(entries: &'a [Entry], id: &str) -> &'a Entry {
        entries.iter().find(|e| e.id == id).unwrap_or_else(|| panic!("no {id} in {entries:?}"))
    }

    #[test]
    fn what_starts() {
        let tree = Tree::new("starts");
        tree.file("xdg/autostart/dirs.desktop", &app("Dirs", ""));
        tree.file("xdg/autostart/gnome.desktop", &app("Gnome", "OnlyShowIn=GNOME;\n"));
        tree.file("xdg/autostart/notkde.desktop", &app("NotKde", "NotShowIn=KDE;\n"));
        tree.file("xdg/autostart/missing.desktop", &app("Missing", "TryExec=no-such-program\n"));
        tree.file("xdg/autostart/off.desktop", &app("Off", "X-GNOME-Autostart-enabled=false\n"));
        tree.file("xdg/autostart/hidden.desktop", &app("Hidden", "Hidden=true\n"));
        tree.file("xdg/autostart/kwallet.desktop", &app("Wallet", ""));
        tree.file("xdg/autostart/later.desktop", &app("Later", "X-GNOME-Autostart-Delay=500\nPath=/tmp\n"));
        tree.file("xdg/autostart/console.desktop", &app("Console", "Terminal=true\n"));
        tree.file("xdg/autostart/link.desktop", "[Desktop Entry]\nType=Link\nURL=https://a\n");
        // The more important system directory wins
        tree.file("xdg2/autostart/dirs.desktop", &app("Other", ""));
        let entries = scan(&tree.dirs(), &["kwallet".into()]);

        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Console (pl)", "Dirs (pl)", "Gnome (pl)", "Hidden (pl)", "Later (pl)", "Missing (pl)", "NotKde (pl)", "Off (pl)", "Wallet (pl)"]);
        let starting: Vec<&str> = entries.iter().filter(|e| e.starts()).map(|e| e.id.as_str()).collect();
        assert_eq!(starting, ["dirs.desktop", "later.desktop"]);
        let dirs = by_id(&entries, "dirs.desktop");
        assert_eq!((dirs.origin, dirs.command.clone()), (Origin::System, vec!["dirs".to_string(), "--flag".to_string()]));
        assert!(!by_id(&entries, "gnome.desktop").applies_here);
        assert!(!by_id(&entries, "notkde.desktop").applies_here);
        assert!(!by_id(&entries, "missing.desktop").applies_here);
        assert!(!by_id(&entries, "off.desktop").enabled);
        assert!(!by_id(&entries, "hidden.desktop").enabled);
        assert!(by_id(&entries, "kwallet.desktop").part_of_session);
        assert!(by_id(&entries, "console.desktop").terminal);
        let later = by_id(&entries, "later.desktop");
        assert_eq!((later.delay, later.working_directory.as_str()), (MAX_DELAY, "/tmp"));
    }

    #[test]
    fn kde_conditions() {
        let tree = Tree::new("conditions");
        let condition = |name: &str, default: &str| format!("X-KDE-autostart-condition={name}rc:Basic Settings:Indexing-Enabled:{default}\n");
        tree.file("xdg/autostart/default-on.desktop", &app("DefaultOn", &condition("none", "true")));
        tree.file("xdg/autostart/default-off.desktop", &app("DefaultOff", &condition("none", "false")));
        tree.file("xdg/autostart/user-off.desktop", &app("UserOff", &condition("indexer", "true")));
        tree.file("xdg/autostart/system-on.desktop", &app("SystemOn", &condition("backup", "false")));
        // The user's setting before the system's
        tree.file("config/indexerrc", "[Other]\nIndexing-Enabled=true\n[Basic Settings]\nIndexing-Enabled[$e]=false\n");
        tree.file("xdg/indexerrc", "[Basic Settings]\nIndexing-Enabled=true\n");
        tree.file("xdg/backuprc", "[Basic Settings]\nIndexing-Enabled = true\n");
        let entries = scan(&tree.dirs(), &[]);
        let starting: Vec<&str> = entries.iter().filter(|e| e.starts()).map(|e| e.id.as_str()).collect();
        assert_eq!(starting, ["default-on.desktop", "system-on.desktop"]);
        // Turned on in the list: its own setting decides, as in Plasma
        assert!(by_id(&entries, "user-off.desktop").enabled);
    }

    #[test]
    fn applications_and_background_services() {
        let tree = Tree::new("kinds");
        tree.file("xdg/autostart/daemon.desktop", &app("Daemon", "NoDisplay=true\n"));
        tree.file("xdg/autostart/helper.desktop", &app("Helper", ""));
        tree.file("xdg/autostart/org.example.chat.desktop", &app("Chat", ""));
        tree.file("data/applications/org.example.chat.desktop", &app("Chat", ""));
        tree.file("config/autostart/mine.desktop", &app("Mine", ""));
        tree.file("config/autostart/agent.desktop", &app("Agent", "NoDisplay=true\n"));
        // A system daemon turned off by the user stays a background service
        tree.file("config/autostart/daemon.desktop", &app("Daemon", "NoDisplay=true\nHidden=true\n"));
        let entries = scan(&tree.dirs(), &[]);
        let background: Vec<&str> = entries.iter().filter(|e| e.background).map(|e| e.id.as_str()).collect();
        assert_eq!(background, ["agent.desktop", "daemon.desktop", "helper.desktop"]);
    }

    #[test]
    fn the_users_files_decide() {
        let tree = Tree::new("users");
        tree.file("xdg/autostart/sync.desktop", &app("Sync", ""));
        tree.file("xdg/autostart/agent.desktop", &app("Agent", ""));
        // A copy turned off, and a file that only hides (no Type)
        tree.file("config/autostart/sync.desktop", &app("Sync", "Hidden=true\n"));
        tree.file("config/autostart/agent.desktop", "[Desktop Entry]\nHidden=true\n");
        tree.file("config/autostart/mine.desktop", &app("Mine", ""));
        let entries = scan(&tree.dirs(), &[]);
        let sync = by_id(&entries, "sync.desktop");
        assert_eq!((sync.origin, sync.enabled), (Origin::Changed, false));
        let agent = by_id(&entries, "agent.desktop");
        assert_eq!((agent.origin, agent.enabled, agent.name.as_str()), (Origin::Changed, false, "Agent (pl)"));
        assert_eq!(by_id(&entries, "mine.desktop").origin, Origin::User);
    }

    #[test]
    fn turning_on_and_off() {
        let tree = Tree::new("switch");
        let dirs = tree.dirs();
        tree.file("xdg/autostart/sync.desktop", &app("Sync", "X-GNOME-Autostart-enabled=false\n"));
        tree.file("xdg/autostart/agent.desktop", &app("Agent", ""));
        tree.file("xdg/autostart/wallet.desktop", &app("Wallet", ""));
        let parts = vec!["wallet".to_string()];
        let entries = scan(&dirs, &parts);

        // Off: a copy with Hidden=true; the system's file stays as it is
        set_enabled(&dirs, &entries, "agent.desktop", false).unwrap();
        assert!(tree.read("config/autostart/agent.desktop").contains("Hidden=true"));
        assert!(!tree.read("xdg/autostart/agent.desktop").contains("Hidden"));
        let entries = scan(&dirs, &parts);
        assert!(!by_id(&entries, "agent.desktop").enabled);
        // On again
        set_enabled(&dirs, &entries, "agent.desktop", true).unwrap();
        let entries = scan(&dirs, &parts);
        assert!(by_id(&entries, "agent.desktop").enabled);

        // Turned off by GNOME's key in the system's file: on through the copy
        set_enabled(&dirs, &entries, "sync.desktop", true).unwrap();
        assert!(tree.read("config/autostart/sync.desktop").contains("X-GNOME-Autostart-enabled=true"));
        let entries = scan(&dirs, &parts);
        assert!(by_id(&entries, "sync.desktop").enabled);

        // A file that only hides: turned on, the user's file goes
        tree.file("config/autostart/agent.desktop", "[Desktop Entry]\nHidden=true\n");
        let entries = scan(&dirs, &parts);
        set_enabled(&dirs, &entries, "agent.desktop", true).unwrap();
        assert!(!tree.0.join("config/autostart/agent.desktop").exists());

        assert_eq!(set_enabled(&dirs, &entries, "wallet.desktop", false).unwrap_err().0, Refusal::NotAllowed);
        assert_eq!(set_enabled(&dirs, &entries, "none.desktop", false).unwrap_err().0, Refusal::NotFound);
    }

    #[test]
    fn adding_and_removing() {
        let tree = Tree::new("add");
        let dirs = tree.dirs();
        tree.file("data/applications/org.kde.kate.desktop", &app("Kate", "NoDisplay=false\n"));
        tree.file("data/applications/kde/org.kde.okular.desktop", &app("Okular", ""));
        tree.file("xdg/autostart/agent.desktop", &app("Agent", ""));
        let entries = scan(&dirs, &[]);

        assert_eq!(add_application(&dirs, &entries, "org.kde.kate.desktop").unwrap(), "org.kde.kate.desktop");
        // A subdirectory of applications/: kde/org.kde.okular.desktop is kde-org.kde.okular.desktop
        assert!(application_file(&dirs, "kde-org.kde.okular.desktop").is_some());
        assert_eq!(add_application(&dirs, &entries, "nothing.desktop").unwrap_err().0, Refusal::NotFound);
        let entries = scan(&dirs, &[]);
        let kate = by_id(&entries, "org.kde.kate.desktop");
        assert_eq!((kate.origin, kate.enabled), (Origin::User, true));

        assert_eq!(remove(&dirs, &entries, "agent.desktop").unwrap_err().0, Refusal::NotAllowed);
        remove(&dirs, &entries, "org.kde.kate.desktop").unwrap();
        assert!(scan(&dirs, &[]).iter().all(|e| e.id != "org.kde.kate.desktop"));
    }

    #[test]
    fn a_key_set_in_its_group() {
        let text = "# comment\n[Desktop Entry]\nName=A\nHidden=false\n\n[Desktop Action x]\nHidden=false\n";
        assert_eq!(set_key(text, "Hidden", "true"), "# comment\n[Desktop Entry]\nName=A\nHidden=true\n\n[Desktop Action x]\nHidden=false\n");
        assert_eq!(set_key("[Desktop Entry]\nName=A\n", "Hidden", "true"), "[Desktop Entry]\nHidden=true\nName=A\n");
        assert_eq!(set_key("Name=A\n", "Hidden", "true"), "[Desktop Entry]\nHidden=true\nName=A\n");
    }
}
