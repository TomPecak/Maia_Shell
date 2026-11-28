# Files service

`maia-files-service` (Rust, `service/`) is the only part of a Maia session that reads and changes
the user's files for the shells and Maia's apps. A file manager only draws.

- **Contract:** `contract/files.capnp` (`FileService`)
- **Socket:** `$XDG_RUNTIME_DIR/maia/files-$WAYLAND_DISPLAY.sock` (or `$MAIA_FILES_SOCKET`)
- **Started by:** the session service (`session.toml`)
- **Based on:** the prototype `TEST/linux_desktop_enviroment/TestIPCFileManager/backend`

| Module | What it does |
|---|---|
| `watch.rs` | A folder in batches (100 entries, then 1000), then its changes (inotify, gathered for 40 ms); search by name below a folder |
| `entry.rs` | One entry: stat, type, icons, whether the user may change it; the XDG folders |
| `mime.rs` | The system's shared-mime-info: types by name (globs2) or by a look at the content, names in the session's language, icons |
| `ops.rs` | New folder, rename, copy and move as jobs: progress, conflicts (replace / skip / keep both, for all), cancelling |
| `trash.rs` | The freedesktop.org trash: into it, its content followed, restore, purge, empty |
| `system.rs` | Places (home, XDG folders), drives (mounts, free space), recent files |
| `rpc.rs` | `FileService` over Cap'n Proto; the disk only on blocking threads |
| `subscription.rs` | Handles: dropping one (or the client going away) stops the watch, search or job |

Rules: paths are absolute; deleting always goes to the trash; only data (MIME types, theme icon
names), never looks.

## Tests

```bash
cd Maia/services/files/service && cargo test --offline
```

`tests/files.rs` starts the real program with a home of its own in a temporary directory (its
trash too) and talks to it over Cap'n Proto like a shell. It never empties the trash: that would
empty the user's trashes on other drives too.
