//! maia-mime: types of files from the system's shared-mime-info database (freedesktop.org), as KDE
//! and GNOME read it, for Maia's services (files: the type of every entry; apps: what opens it).
//! The type of a name (globs2), the system's name of a type in the session's language
//! (`<media>/<subtype>.xml`), its icon and the generic icon to fall back on (icons,
//! generic-icons), aliases, and the types a type is a kind of (subclasses: a C source is text).
//!
//! Read once at start from every `mime` directory of the data directories (the first one winning
//! for a pattern), on a blocking thread: a few thousand short lines. The names of types are read
//! when a type is first met and kept.
//!
//! The content of a file is looked at only when its name says nothing: empty, an executable, or
//! text (valid UTF-8 without NUL bytes in its first bytes); a real magic database is for later.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A pattern of globs2 that is more than a literal name or an extension ("*.so.[0-9]*")
struct Glob {
    weight: u32,
    pattern: glob::Pattern,
    case_sensitive: bool,
    length: usize,
    mime: String,
}

#[derive(Default)]
pub struct MimeDb {
    /// Literal names ("Makefile"), lower case unless case-sensitive
    literal: HashMap<String, (u32, String)>,
    literal_cs: HashMap<String, (u32, String)>,
    /// Extensions with their dot (".tar.gz"), lower case unless case-sensitive
    extension: HashMap<String, (u32, String)>,
    extension_cs: HashMap<String, (u32, String)>,
    globs: Vec<Glob>,
    aliases: HashMap<String, String>,
    icons: HashMap<String, String>,
    generic_icons: HashMap<String, String>,
    /// The types a type is a kind of (subclasses: "text/x-csrc" → "text/plain")
    parents: HashMap<String, Vec<String>>,
    /// The mime directories, for the names of types
    dirs: Vec<PathBuf>,
    languages: Vec<String>,
    comments: Mutex<HashMap<String, String>>,
}

/// A simple extension pattern: "*." followed by no wildcard
fn extension_of(pattern: &str) -> Option<&str> {
    let rest = pattern.strip_prefix('*')?;
    (rest.starts_with('.') && !rest.contains(['*', '?', '['])).then_some(rest)
}

fn has_wildcard(pattern: &str) -> bool {
    pattern.contains(['*', '?', '['])
}

impl MimeDb {
    /// The database of the `mime` directories below `data_dirs`, the preferred first. Blocking.
    pub fn load(data_dirs: &[PathBuf], languages: Vec<String>) -> MimeDb {
        let mut db = MimeDb { languages, ..MimeDb::default() };
        // The last directory first, so that a preferred one replaces what it says again
        for dir in data_dirs.iter().rev() {
            let dir = dir.join("mime");
            if !dir.is_dir() {
                continue;
            }
            db.dirs.insert(0, dir.clone());
            if let Ok(text) = std::fs::read_to_string(dir.join("globs2")) {
                db.read_globs(&text);
            }
            if let Ok(text) = std::fs::read_to_string(dir.join("subclasses")) {
                for (child, parent) in text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(' ')) {
                    let parents = db.parents.entry(child.trim().to_string()).or_default();
                    if !parents.iter().any(|p| p == parent.trim()) {
                        parents.push(parent.trim().to_string());
                    }
                }
            }
            for (file, map) in [("aliases", 0), ("icons", 1), ("generic-icons", 2)] {
                let Ok(text) = std::fs::read_to_string(dir.join(file)) else { continue };
                for line in text.lines().filter(|l| !l.starts_with('#')) {
                    let pair = if map == 0 { line.split_once(' ') } else { line.split_once(':') };
                    let Some((a, b)) = pair else { continue };
                    let target = match map {
                        0 => &mut db.aliases,
                        1 => &mut db.icons,
                        _ => &mut db.generic_icons,
                    };
                    target.insert(a.trim().to_string(), b.trim().to_string());
                }
            }
        }
        db
    }

    /// One globs2 file. In a file the heavier pattern of a name wins ("*.png": image/png 50 over
    /// image/apng 40); a preferred directory's file replaces what the others said.
    fn read_globs(&mut self, text: &str) {
        let mut this_file: HashMap<(String, bool), u32> = HashMap::new();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut fields = line.splitn(4, ':');
            let (Some(weight), Some(mime), Some(pattern)) = (fields.next(), fields.next(), fields.next()) else { continue };
            let case_sensitive = fields.next().is_some_and(|flags| flags.split(',').any(|f| f == "cs"));
            let Ok(weight) = weight.parse::<u32>() else { continue };
            if pattern == "__NOGLOBS__" {
                continue;
            }
            let key = if case_sensitive { pattern.to_string() } else { pattern.to_lowercase() };
            let value = (weight, mime.to_string());
            match this_file.get(&(key.clone(), case_sensitive)) {
                Some(heavier) if *heavier >= weight => continue,
                _ => {
                    this_file.insert((key.clone(), case_sensitive), weight);
                }
            }
            if let Some(extension) = extension_of(&key) {
                let map = if case_sensitive { &mut self.extension_cs } else { &mut self.extension };
                map.insert(extension.to_string(), value);
            } else if !has_wildcard(pattern) {
                let map = if case_sensitive { &mut self.literal_cs } else { &mut self.literal };
                map.insert(key, value);
            } else if let Ok(compiled) = glob::Pattern::new(&key) {
                self.globs.retain(|g| !(g.pattern.as_str() == key && g.case_sensitive == case_sensitive));
                self.globs.push(Glob { weight, pattern: compiled, case_sensitive, length: pattern.len(), mime: mime.to_string() });
            }
        }
    }

    /// The type an alias stands for ("application/x-pdf" → "application/pdf")
    pub fn canonical(&self, mime: &str) -> String {
        self.aliases.get(mime).cloned().unwrap_or_else(|| mime.to_string())
    }

    /// The type and the ones it is a kind of, the nearest first: the database's subclasses, then
    /// what the specification implies (every text is text/plain, every file that is not a folder
    /// application/octet-stream). "text/x-csrc" → text/x-csrc, text/plain, application/octet-stream.
    pub fn ancestors(&self, mime: &str) -> Vec<String> {
        let mut list = vec![self.canonical(mime)];
        let mut next = 0;
        while next < list.len() {
            let current = list[next].clone();
            next += 1;
            let mut parents: Vec<String> = self.parents.get(&current).cloned().unwrap_or_default();
            if parents.is_empty() && current.starts_with("text/") && current != "text/plain" {
                parents.push("text/plain".into());
            }
            for parent in parents {
                let parent = self.canonical(&parent);
                if !list.contains(&parent) {
                    list.push(parent);
                }
            }
        }
        let fallback = "application/octet-stream".to_string();
        let is_stream = list[0].starts_with("inode/") || list[0].starts_with("x-scheme-handler/");
        if !is_stream && !list.contains(&fallback) {
            list.push(fallback);
        }
        list
    }

    /// The type a name says, None when it says nothing. The rules of the specification: a
    /// literal name, then the longest extension, then the other patterns (the heaviest, then the
    /// longest); case-sensitive patterns before the others.
    pub fn type_of_name(&self, name: &str) -> Option<String> {
        let lower = name.to_lowercase();
        if let Some((_, mime)) = self.literal_cs.get(name).or_else(|| self.literal.get(&lower)) {
            return Some(self.canonical(mime));
        }
        // Every suffix from a dot on, the longest first: "a.tar.gz" tries ".tar.gz", then ".gz"
        for (at, _) in name.char_indices().filter(|(_, c)| *c == '.') {
            let suffix = &name[at..];
            if let Some((_, mime)) = self.extension_cs.get(suffix).or_else(|| self.extension.get(&suffix.to_lowercase())) {
                return Some(self.canonical(mime));
            }
        }
        let options = |cs: bool| glob::MatchOptions { case_sensitive: cs, require_literal_separator: false, require_literal_leading_dot: false };
        self.globs
            .iter()
            .filter(|g| g.pattern.matches_with(name, options(g.case_sensitive)))
            .max_by_key(|g| (g.weight, g.length))
            .map(|g| self.canonical(&g.mime))
    }

    /// The type of a file that is not a folder: by its name, else by a look at its content.
    /// Blocking when the name says nothing.
    pub fn type_of_file(&self, path: &Path, name: &str, size: u64, executable: bool) -> String {
        if let Some(mime) = self.type_of_name(name) {
            return mime;
        }
        if size == 0 {
            return "application/x-zerosize".into();
        }
        let mut head = [0u8; 512];
        let read = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
        let head = &head[..read];
        if head.starts_with(b"\x7fELF") || (executable && head.starts_with(b"#!")) {
            return if head.starts_with(b"#!") { "application/x-shellscript".into() } else { "application/x-executable".into() };
        }
        if read > 0 && !head.contains(&0) && looks_like_utf8(head) {
            return "text/plain".into();
        }
        "application/octet-stream".into()
    }

    /// The icon of a type in the icon theme
    pub fn icon(&self, mime: &str) -> String {
        self.icons.get(mime).cloned().unwrap_or_else(|| mime.replace('/', "-"))
    }

    /// The icon to fall back on: the database's, else the media's generic one ("image-x-generic")
    pub fn generic_icon(&self, mime: &str) -> String {
        if let Some(icon) = self.generic_icons.get(mime) {
            return icon.clone();
        }
        let media = mime.split('/').next().unwrap_or("application");
        match media {
            "inode" => "folder".into(),
            "application" => "application-x-generic".into(),
            media => format!("{media}-x-generic"),
        }
    }

    /// The system's name of a type in the session's language ("Dokument PDF"), the type itself when
    /// the database has none. Reads one small file the first time a type is met.
    pub fn name(&self, mime: &str) -> String {
        if let Some(name) = self.comments.lock().unwrap().get(mime) {
            return name.clone();
        }
        let name = self.read_comment(mime).unwrap_or_else(|| mime.to_string());
        self.comments.lock().unwrap().insert(mime.to_string(), name.clone());
        name
    }

    fn read_comment(&self, mime: &str) -> Option<String> {
        let (media, subtype) = mime.split_once('/')?;
        if subtype.contains('/') || subtype.contains("..") {
            return None;
        }
        for dir in &self.dirs {
            let Ok(text) = std::fs::read_to_string(dir.join(media).join(format!("{subtype}.xml"))) else { continue };
            let Ok(document) = roxmltree::Document::parse(&text) else { continue };
            let comments: Vec<(Option<&str>, &str)> = document
                .descendants()
                .filter(|n| n.has_tag_name("comment"))
                .filter_map(|n| Some((n.attribute(("http://www.w3.org/XML/1998/namespace", "lang")), n.text()?)))
                .collect();
            for language in &self.languages {
                if let Some((_, text)) = comments.iter().find(|(lang, _)| *lang == Some(language.as_str())) {
                    return Some(text.to_string());
                }
            }
            if let Some((_, text)) = comments.iter().find(|(lang, _)| lang.is_none()) {
                return Some(text.to_string());
            }
        }
        None
    }
}

/// Valid UTF-8, allowing a character cut at the end of the bytes read
fn looks_like_utf8(bytes: &[u8]) -> bool {
    match std::str::from_utf8(bytes) {
        Ok(_) => true,
        Err(error) => error.error_len().is_none() && bytes.len() - error.valid_up_to() < 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (MimeDb, PathBuf) {
        let root = std::env::temp_dir().join(format!("maia-files-mime-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&root);
        let mime = root.join("mime");
        std::fs::create_dir_all(mime.join("application")).unwrap();
        std::fs::write(
            mime.join("globs2"),
            "# a comment\n\
             50:application/pdf:*.pdf\n\
             50:application/gzip:*.gz\n\
             55:application/x-compressed-tar:*.tar.gz\n\
             50:text/x-makefile:makefile\n\
             50:text/x-genie:*.gs:cs\n\
             50:application/x-sharedlib:*.so.[0-9]*\n\
             10:text/x-readme:readme*\n\
             50:application/x-old:*.old\n",
        )
        .unwrap();
        std::fs::write(mime.join("aliases"), "application/x-old application/x-new\n").unwrap();
        std::fs::write(mime.join("subclasses"), "text/x-csrc text/x-c\ntext/x-c text/plain\napplication/x-new application/zip\n").unwrap();
        std::fs::write(mime.join("icons"), "application/pdf:application-pdf\n").unwrap();
        std::fs::write(mime.join("generic-icons"), "application/pdf:x-office-document\n").unwrap();
        std::fs::write(
            mime.join("application/pdf.xml"),
            r#"<?xml version="1.0"?><mime-type xmlns="http://www.freedesktop.org/standards/shared-mime-info" type="application/pdf">
               <comment>PDF document</comment><comment xml:lang="pl">Dokument PDF</comment></mime-type>"#,
        )
        .unwrap();
        (MimeDb::load(std::slice::from_ref(&root), vec!["pl_PL".into(), "pl".into()]), root)
    }

    #[test]
    fn names_by_their_patterns() {
        let (db, root) = db();
        assert_eq!(db.type_of_name("Report.PDF").as_deref(), Some("application/pdf"));
        // The longest extension wins
        assert_eq!(db.type_of_name("backup.tar.gz").as_deref(), Some("application/x-compressed-tar"));
        assert_eq!(db.type_of_name("photo.gz").as_deref(), Some("application/gzip"));
        assert_eq!(db.type_of_name("Makefile").as_deref(), Some("text/x-makefile"));
        // Case-sensitive patterns only in their case
        assert_eq!(db.type_of_name("x.gs").as_deref(), Some("text/x-genie"));
        assert_eq!(db.type_of_name("x.GS"), None);
        assert_eq!(db.type_of_name("libfoo.so.6").as_deref(), Some("application/x-sharedlib"));
        assert_eq!(db.type_of_name("README.md").as_deref(), Some("text/x-readme"));
        // Aliases give the type itself
        assert_eq!(db.type_of_name("a.old").as_deref(), Some("application/x-new"));
        assert_eq!(db.type_of_name("nothing"), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn icons_and_names_of_types() {
        let (db, root) = db();
        assert_eq!(db.icon("application/pdf"), "application-pdf");
        assert_eq!(db.icon("image/png"), "image-png");
        assert_eq!(db.generic_icon("application/pdf"), "x-office-document");
        assert_eq!(db.generic_icon("image/png"), "image-x-generic");
        assert_eq!(db.generic_icon("application/zip"), "application-x-generic");
        assert_eq!(db.name("application/pdf"), "Dokument PDF");
        assert_eq!(db.name("image/png"), "image/png");
        assert_eq!(db.name("../../etc/passwd"), "../../etc/passwd");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn content_when_the_name_says_nothing() {
        let (db, root) = db();
        let dir = root.join("files");
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(dir.join(name), bytes).unwrap();
            db.type_of_file(&dir.join(name), name, bytes.len() as u64, false)
        };
        assert_eq!(write("notes", "Zażółć gęślą jaźń\n".as_bytes()), "text/plain");
        assert_eq!(write("blob", &[0, 1, 2, 3]), "application/octet-stream");
        assert_eq!(write("program", b"\x7fELF\x02\x01"), "application/x-executable");
        assert_eq!(db.type_of_file(&dir.join("empty"), "empty", 0, false), "application/x-zerosize");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_kinds_of_a_type() {
        let (db, root) = db();
        assert_eq!(db.ancestors("text/x-csrc"), ["text/x-csrc", "text/x-c", "text/plain", "application/octet-stream"]);
        // Implied: any text is text/plain
        assert_eq!(db.ancestors("text/markdown"), ["text/markdown", "text/plain", "application/octet-stream"]);
        // An alias is its type
        assert_eq!(db.ancestors("application/x-old"), ["application/x-new", "application/zip", "application/octet-stream"]);
        assert_eq!(db.ancestors("inode/directory"), ["inode/directory"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_systems_database_is_read() {
        let db = MimeDb::load(&[PathBuf::from("/usr/share")], vec!["en".into()]);
        if db.dirs.is_empty() {
            return;
        }
        assert_eq!(db.type_of_name("a.png").as_deref(), Some("image/png"));
        assert_eq!(db.type_of_name("a.tar.gz").as_deref(), Some("application/x-compressed-tar"));
        assert!(!db.name("application/pdf").contains('/'));
    }
}

/// The data directories, as the session sets them ($XDG_DATA_HOME first)
pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    dirs.extend(home);
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for dir in system.split(':').filter(|d| !d.is_empty()).map(PathBuf::from) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The session's languages, the preferred first ("pl_PL.UTF-8" gives "pl_PL" and "pl")
pub fn languages() -> Vec<String> {
    let get = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| get(v)).unwrap_or_default();
    let mut values: Vec<String> = Vec::new();
    if !matches!(locale.as_str(), "" | "C" | "POSIX") {
        values.extend(get("LANGUAGE").unwrap_or_default().split(':').map(str::to_string));
    }
    values.push(locale);
    let mut list: Vec<String> = Vec::new();
    for value in &values {
        let locale = value.split(['.', '@']).next().unwrap_or("");
        if locale.is_empty() || locale == "C" || locale == "POSIX" {
            continue;
        }
        let language = locale.split('_').next().unwrap_or(locale);
        for candidate in [locale, language] {
            if !list.iter().any(|l| l == candidate) {
                list.push(candidate.to_string());
            }
        }
    }
    list
}
