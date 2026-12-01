//! Starting applications from their desktop entries, with files or URLs (Exec= and its field
//! codes, as the Desktop Entry Specification has them):
//!
//!   %f  one file (a path)       more files: one process for each
//!   %F  the files (paths)
//!   %u  one URL                 more URLs: one process for each
//!   %U  the URLs
//!   %i  --icon <Icon=>,  %c  Name=,  %k  the desktop file;  the deprecated ones dropped
//!
//! Local files are paths for %f/%F and file:// URLs for %u/%U; a Terminal=true entry runs in the
//! user's terminal (terminals.rs). A program gets the activation token of the click
//! (XDG_ACTIVATION_TOKEN, DESKTOP_STARTUP_ID). The session starts it (starter.rs);
//! without a session it starts here, in its own process group.

use std::path::{Path, PathBuf};

use crate::desktop::DesktopEntry;

/// Splits Exec= into words (quoting rules of the specification)
pub fn split_exec(exec: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_word = true;
                while let Some(q) = chars.next() {
                    match q {
                        '"' => break,
                        '\\' => {
                            if let Some(escaped) = chars.next() {
                                word.push(escaped);
                            }
                        }
                        other => word.push(other),
                    }
                }
            }
            ' ' | '\t' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            other => {
                in_word = true;
                word.push(other);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    words
}

/// A local path of a file URL or a path ("file:///a%20b" → "/a b"); None for other URLs
pub fn local_path(uri: &str) -> Option<String> {
    if uri.starts_with('/') {
        return Some(uri.to_string());
    }
    let rest = uri.strip_prefix("file://")?;
    // file://host/path: only the local host
    let path = if rest.starts_with('/') { rest } else { rest.strip_prefix("localhost")? };
    Some(percent_decode(path))
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// "/a b" → "file:///a%20b"; URLs as they are
pub fn to_uri(item: &str) -> String {
    if !item.starts_with('/') {
        return item.to_string();
    }
    let mut out = String::from("file://");
    for byte in item.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~!$&'()*+,;=:@".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The command lines for these files: usually one; one for each file when Exec= takes one (%f, %u)
pub fn command_lines(app: &DesktopEntry, items: &[String]) -> Vec<Vec<String>> {
    let words = split_exec(&app.exec);
    let single = words.iter().any(|w| w == "%f" || w == "%u");
    let groups: Vec<Vec<String>> = if single && items.len() > 1 { items.iter().map(|i| vec![i.clone()]).collect() } else { vec![items.to_vec()] };
    groups
        .iter()
        .map(|group| {
            let mut args = Vec::new();
            for word in &words {
                match word.as_str() {
                    "%f" | "%F" => args.extend(group.iter().map(|i| local_path(i).unwrap_or_else(|| i.clone()))),
                    "%u" | "%U" => args.extend(group.iter().map(|i| to_uri(&local_path(i).unwrap_or_else(|| i.clone())))),
                    "%i" => {
                        if !app.icon.is_empty() {
                            args.push("--icon".to_string());
                            args.push(app.icon.clone());
                        }
                    }
                    "%c" => args.push(app.name.clone()),
                    "%k" => args.push(app.file.clone()),
                    "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
                    _ => args.push(word.replace("%%", "%")),
                }
            }
            args
        })
        .collect()
}

/// A program by name in PATH (or a path)
pub fn find_program(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let executable = |p: &Path| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if name.contains('/') {
        let path = PathBuf::from(name);
        return executable(&path).then_some(path);
    }
    let paths = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into());
    std::env::split_paths(&paths).map(|dir| dir.join(name)).find(|p| executable(p))
}

/// One process to start: the program found, its arguments, what goes on top of the session's
/// environment, where it runs
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    pub app_id: String,
    pub command: Vec<String>,
    pub environment: Vec<(String, String)>,
    pub working_directory: String,
}

/// The activation token of the click, as the programs read it
pub fn token_environment(activation_token: &str) -> Vec<(String, String)> {
    if activation_token.is_empty() {
        Vec::new()
    } else {
        vec![("XDG_ACTIVATION_TOKEN".to_string(), activation_token.to_string()), ("DESKTOP_STARTUP_ID".to_string(), activation_token.to_string())]
    }
}

/// What starting `app` with `items` means: one process, or one for each item (%f, %u); a
/// Terminal=true entry in `terminal` (the user's default: terminals.rs). An error when there is
/// nothing to start.
pub fn prepare(app: &DesktopEntry, items: &[String], activation_token: &str, terminal: Option<&DesktopEntry>) -> Result<Vec<Start>, String> {
    let mut starts = Vec::new();
    for mut args in command_lines(app, items) {
        if args.is_empty() {
            return Err(format!("“{}” has no command to start", app.name));
        }
        let Some(program) = find_program(&args[0]) else { return Err(format!("“{}” is not installed", args[0])) };
        args[0] = program.to_string_lossy().into_owned();
        if app.terminal {
            let Some(terminal) = terminal else { return Err("No terminal is installed".into()) };
            let mut start = crate::terminals::run_in(terminal, args, &app.path, activation_token)?;
            // It is the application's start, in the terminal
            start.app_id = app.id.clone();
            starts.push(start);
            continue;
        }
        starts.push(Start { app_id: app.id.clone(), command: args, environment: token_environment(activation_token), working_directory: app.path.clone() });
    }
    Ok(starts)
}

/// Starts a process here, without a session (tests, outside Maia). Must run inside the tokio
/// LocalSet of the service (the reaping task is local).
#[allow(unsafe_code)]
pub fn spawn_here(start: &Start) -> Result<(), String> {
    let mut command = tokio::process::Command::new(&start.command[0]);
    command.args(&start.command[1..]).stdin(std::process::Stdio::null());
    // A session of its own, without a controlling terminal (a process group in the background
    // of one is stopped when it touches it: maia-session-service's procs.rs)
    // SAFETY: only setsid in the child, which is async-signal-safe
    unsafe {
        command.pre_exec(|| if libc::setsid() < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
    }
    if !start.working_directory.is_empty() && Path::new(&start.working_directory).is_dir() {
        command.current_dir(&start.working_directory);
    }
    command.env_remove("XDG_ACTIVATION_TOKEN").env_remove("DESKTOP_STARTUP_ID");
    command.envs(start.environment.iter().cloned());
    let mut child = command.spawn().map_err(|e| format!("“{}” did not start: {e}", start.command[0]))?;
    tokio::task::spawn_local(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(exec: &str) -> DesktopEntry {
        DesktopEntry { name: "Viewer".into(), icon: "viewer".into(), file: "/apps/viewer.desktop".into(), exec: exec.into(), ..Default::default() }
    }

    #[test]
    fn field_codes() {
        let files = vec!["/home/a/x y.txt".to_string(), "file:///home/a/b%20c.txt".to_string()];
        assert_eq!(command_lines(&app("view %F"), &files), [vec!["view", "/home/a/x y.txt", "/home/a/b c.txt"]]);
        assert_eq!(
            command_lines(&app("view %U"), &files),
            [vec!["view", "file:///home/a/x%20y.txt", "file:///home/a/b%20c.txt"]]
        );
        // One file a time: a process for each
        assert_eq!(command_lines(&app("view --one %f"), &files), [vec!["view", "--one", "/home/a/x y.txt"], vec!["view", "--one", "/home/a/b c.txt"]]);
        assert_eq!(command_lines(&app("view %i %c %k"), &[]), [vec!["view", "--icon", "viewer", "Viewer", "/apps/viewer.desktop"]]);
        assert_eq!(command_lines(&app("\"/opt/my app/run\" --name=\"a b\" 100%% %u"), &["https://x.org/?q=1".to_string()]),
                   [vec!["/opt/my app/run", "--name=a b", "100%", "https://x.org/?q=1"]]);
        // No place for files: the program alone
        assert_eq!(command_lines(&app("view"), &files), [vec!["view"]]);
    }

    #[test]
    fn paths_and_uris() {
        assert_eq!(local_path("file:///a/b%C3%B3%20c").as_deref(), Some("/a/bó c"));
        assert_eq!(local_path("file://localhost/a").as_deref(), Some("/a"));
        assert_eq!(local_path("file://other/a"), None);
        assert_eq!(local_path("https://x"), None);
        assert_eq!(to_uri("/a/ó b#"), "file:///a/%C3%B3%20b%23");
        assert!(find_program("sh").is_some());
        assert!(find_program("no-such-program-here").is_none());
    }
}
