//! Terminals: the installed ones (desktop entries in the category TerminalEmulator), the user's
//! default, and how a terminal opens a folder or runs a program (Terminal=true entries, htop, vim).
//!
//! The default is the one KDE has ($XDG_CONFIG_HOME/kdeglobals, [General] TerminalService, the
//! desktop entry, or TerminalApplication, the program), so Dolphin and Maia open the same one;
//! else $TERMINAL; else Konsole, GNOME's terminals, then the first one installed.
//!
//! Terminals take a folder and a program by options of their own; the known ones are listed here,
//! any other one gets the folder as its working directory only and "-e" for a program.

use std::path::{Path, PathBuf};

use crate::desktop::DesktopEntry;
use crate::index::{Dirs, Index};
use crate::launch::{self, Start};

/// The options of a terminal: the folder to start in, and what comes before a program to run
struct Options {
    workdir: fn(&str) -> Vec<String>,
    run: &'static [&'static str],
}

fn options_of(program: &str) -> Options {
    let pair = |option: &'static str| -> fn(&str) -> Vec<String> {
        match option {
            "--workdir" => |d| vec!["--workdir".into(), d.into()],
            "--working-directory" => |d| vec!["--working-directory".into(), d.into()],
            "--working-directory=" => |d| vec![format!("--working-directory={d}")],
            "--directory" => |d| vec!["--directory".into(), d.into()],
            "start --cwd" => |d| vec!["start".into(), "--cwd".into(), d.into()],
            _ => |_| Vec::new(),
        }
    };
    let (workdir, run): (&'static str, &'static [&'static str]) = match program {
        "konsole" => ("--workdir", &["-e"]),
        "gnome-terminal" => ("--working-directory=", &["--"]),
        "kgx" => ("--working-directory", &["-e"]),
        "ptyxis" => ("--working-directory", &["--"]),
        "xfce4-terminal" => ("--working-directory", &["-x"]),
        "tilix" => ("--working-directory", &["-e"]),
        "terminator" => ("--working-directory", &["-x"]),
        "alacritty" => ("--working-directory", &["-e"]),
        "foot" => ("--working-directory=", &[]),
        "kitty" => ("--directory", &[]),
        "wezterm" => ("start --cwd", &["--"]),
        // xterm, x-terminal-emulator and the unknown ones: the working directory of the process
        _ => ("", &["-e"]),
    };
    Options { workdir: pair(workdir), run }
}

/// The words of Exec= without its field codes ("konsole", "gnome-terminal --window")
fn base_command(app: &DesktopEntry) -> Vec<String> {
    launch::split_exec(&app.exec).into_iter().filter(|w| !(w.len() == 2 && w.starts_with('%'))).collect()
}

fn program_name(app: &DesktopEntry) -> String {
    base_command(app).first().map(|p| Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).unwrap_or_default()
}

/// The installed terminals, by name
pub fn list(index: &Index) -> Vec<&DesktopEntry> {
    index.apps.iter().filter(|a| a.categories.iter().any(|c| c == "TerminalEmulator")).collect()
}

/// [General] of kdeglobals (the user's file first, then the system's)
fn kde_general(dirs: &Dirs) -> (String, String) {
    let mut files = vec![dirs.config_home.join("kdeglobals")];
    files.extend(dirs.config_dirs.iter().map(|d| d.join("kdeglobals")));
    let (mut service, mut application) = (String::new(), String::new());
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let mut in_general = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_general = line == "[General]";
                continue;
            }
            if !in_general {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                match key.trim() {
                    "TerminalService" if service.is_empty() => service = value.trim().to_string(),
                    "TerminalApplication" if application.is_empty() => application = value.trim().to_string(),
                    _ => {}
                }
            }
        }
    }
    (service, application)
}

/// The user's terminal, else the first one of the usual ones installed
pub fn default<'a>(index: &'a Index, dirs: &Dirs) -> Option<&'a DesktopEntry> {
    let terminals = list(index);
    let (service, application) = kde_general(dirs);
    if let Some(t) = terminals.iter().find(|t| !service.is_empty() && t.id == service) {
        return Some(t);
    }
    let by_program = |program: &str| {
        let name = Path::new(program.split_whitespace().next().unwrap_or("")).file_name().map(|n| n.to_string_lossy().into_owned());
        terminals.iter().find(|t| Some(program_name(t)) == name).copied()
    };
    if !application.is_empty() {
        if let Some(t) = by_program(&application) {
            return Some(t);
        }
    }
    if let Some(t) = std::env::var("TERMINAL").ok().filter(|t| !t.is_empty()).and_then(|t| by_program(&t)) {
        return Some(t);
    }
    for id in ["org.kde.konsole.desktop", "org.gnome.Ptyxis.desktop", "org.gnome.Console.desktop", "org.gnome.Terminal.desktop"] {
        if let Some(t) = terminals.iter().find(|t| t.id == id) {
            return Some(t);
        }
    }
    terminals.first().copied()
}

/// The terminal in a folder
pub fn open_in(terminal: &DesktopEntry, folder: &str, activation_token: &str) -> Result<Start, String> {
    let mut command = base_command(terminal);
    if command.is_empty() {
        return Err(format!("“{}” has no command to start", terminal.name));
    }
    command.extend((options_of(&program_name(terminal)).workdir)(folder));
    finish(terminal, command, folder, activation_token)
}

/// The terminal running a program (the command line of a Terminal=true entry)
pub fn run_in(terminal: &DesktopEntry, program: Vec<String>, working_directory: &str, activation_token: &str) -> Result<Start, String> {
    let mut command = base_command(terminal);
    if command.is_empty() {
        return Err(format!("“{}” has no command to start", terminal.name));
    }
    command.extend(options_of(&program_name(terminal)).run.iter().map(|s| s.to_string()));
    command.extend(program);
    finish(terminal, command, working_directory, activation_token)
}

fn finish(terminal: &DesktopEntry, mut command: Vec<String>, working_directory: &str, activation_token: &str) -> Result<Start, String> {
    let Some(found) = launch::find_program(&command[0]) else { return Err(format!("“{}” is not installed", command[0])) };
    command[0] = found.to_string_lossy().into_owned();
    Ok(Start {
        app_id: terminal.id.clone(),
        command,
        environment: launch::token_environment(activation_token),
        working_directory: working_directory.to_string(),
    })
}

/// The user's choice, in kdeglobals as KDE writes it (TerminalService, TerminalApplication), the
/// other lines as they were. Blocking.
pub fn set_default(dirs: &Dirs, terminal: &DesktopEntry) -> Result<(), String> {
    let path: PathBuf = dirs.config_home.join("kdeglobals");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let values = [("TerminalApplication", program_name(terminal)), ("TerminalService", terminal.id.clone())];
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let general = match lines.iter().position(|l| l.trim() == "[General]") {
        Some(i) => i,
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[General]".into());
            lines.len() - 1
        }
    };
    let end = lines[general + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |i| general + 1 + i);
    let mut insert_at = end;
    while insert_at > general + 1 && lines[insert_at - 1].trim().is_empty() {
        insert_at -= 1;
    }
    for (key, value) in values {
        let line = format!("{key}={value}");
        match lines[general + 1..insert_at].iter().position(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key)) {
            Some(i) => lines[general + 1 + i] = line,
            None => {
                lines.insert(insert_at, line);
                insert_at += 1;
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::create_dir_all(&dirs.config_home).map_err(|e| e.to_string())?;
    let temporary = path.with_extension(format!("maia-{}", std::process::id()));
    std::fs::write(&temporary, out).map_err(|e| format!("The choice was not saved: {e}"))?;
    std::fs::rename(&temporary, &path).map_err(|e| format!("The choice was not saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, exec: &str) -> DesktopEntry {
        DesktopEntry { id: id.into(), name: id.into(), exec: exec.into(), categories: vec!["System".into(), "TerminalEmulator".into()], ..Default::default() }
    }

    #[test]
    fn folders_and_programs() {
        // The program is looked up in PATH: sh stands in for the terminal
        let konsole = entry("org.kde.konsole.desktop", "sh");
        let open = open_in(&konsole, "/tmp/a b", "t").unwrap();
        assert_eq!(open.working_directory, "/tmp/a b");
        assert_eq!((options_of("konsole").workdir)("/x"), ["--workdir", "/x"]);
        assert_eq!((options_of("gnome-terminal").workdir)("/x"), ["--working-directory=/x"]);
        assert_eq!((options_of("wezterm").workdir)("/x"), ["start", "--cwd", "/x"]);
        assert!((options_of("xterm").workdir)("/x").is_empty());
        let run = run_in(&konsole, vec!["/usr/bin/htop".into()], "/tmp", "tok").unwrap();
        assert_eq!(run.command[1..], ["-e", "/usr/bin/htop"]);
        assert_eq!(run.working_directory, "/tmp");
        assert!(run.environment.contains(&("XDG_ACTIVATION_TOKEN".to_string(), "tok".to_string())));
        let unknown = run_in(&entry("my.term.desktop", "sh --fancy %u"), vec!["vim".into()], "/", "").unwrap();
        assert_eq!(unknown.command[1..], ["--fancy", "-e", "vim"]);
    }

    #[test]
    fn the_users_choice_in_kdeglobals() {
        let root = std::env::temp_dir().join(format!("maia-apps-terminals-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("kdeglobals"), "[General]\nColorScheme=BreezeDark\n\n[KDE]\nSingleClick=false\n").unwrap();
        let dirs = Dirs { data: vec![], config_home: root.clone(), config_dirs: vec![], desktops: vec![], languages: vec![] };
        let mut kate = entry("org.kde.kate.desktop", "kate");
        kate.categories = vec!["Utility".into()];
        let index = Index::from_apps(vec![entry("org.kde.konsole.desktop", "konsole"), entry("com.mitchellh.ghostty.desktop", "ghostty"), kate]);
        assert_eq!(list(&index).len(), 2);
        assert_eq!(default(&index, &dirs).map(|t| t.id.as_str()), Some("org.kde.konsole.desktop"));
        set_default(&dirs, &index.apps[1]).unwrap();
        let text = std::fs::read_to_string(root.join("kdeglobals")).unwrap();
        assert_eq!(text, "[General]\nColorScheme=BreezeDark\nTerminalApplication=ghostty\nTerminalService=com.mitchellh.ghostty.desktop\n\n[KDE]\nSingleClick=false\n");
        assert_eq!(default(&index, &dirs).map(|t| t.id.as_str()), Some("com.mitchellh.ghostty.desktop"));
        set_default(&dirs, &index.apps[0]).unwrap();
        assert!(std::fs::read_to_string(root.join("kdeglobals")).unwrap().contains("TerminalService=org.kde.konsole.desktop\n"));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
