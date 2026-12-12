# Maia Files

`maia-files-app [<folder>|trash:] [--view details|large|medium] [--search <text>] [--details]`: the
file manager of Maia. A program of its own, not a window of the shell: a big folder or a crash
never holds up the shell, other programs open it (`org.maia.files.desktop` opens
`inode/directory`), and it is a window on the taskbar like any other. One process per session: a
second start opens a window in the running one (`src/SingleInstance`, the socket
`$XDG_RUNTIME_DIR/maia/files-window-$WAYLAND_DISPLAY.sock`), brought to the front with that
start's activation token.

## Not a monolith

| Part | What it is |
|---|---|
| `Maia/services/files` | `maia-files-service` (Rust) and `Maia.Files`: folders, search, the trash, jobs; the model with sorting, filter and selection |
| `Maia/services/apps` | `maia-apps-service` (Rust) and `Maia.Apps`: what opens a type, Open with, the user's default, launching (through the session) |
| `qml/` | The desktop face: Lumen's File Explorer (from the TestIPCFileManager prototype), QML module `Maia.FilesApp` compiled into the program |
| `src/Explorer` | What the face says and shows about paths: names of places, the breadcrumb, sizes and dates in words, icon fallbacks, the system clipboard of files |
| `src/IconProvider.h` | Every icon of the theme (`FileIcon.qml`, `image://icon/`): through KDE's icon engine with a palette from Lumen's light or dark |

The face's own state stays in QML (`ExplorerTab.qml`): the location and its history, tabs, the
view, the sorting. The rows and their selection are the C++ model's.
What it remembers between runs is the program's own, not the services' (`src/ExplorerSettings`,
`~/.config/maia/<version>/maia-files-app.json`): the view a new tab starts with, the last one the
user chose (`--view` is for its window only).

## The look

The desktop face uses the Lumen frontend's theme and components (`import LumenFrontend`), found
like the shell finds them (`$MAIA_FRONTENDS_PATH` or `<prefix>/frontends`, `$MAIA_FILES_FRONTEND` =
`Lumen`). Layout after Windows 11's File Explorer: tabs in the title bar, the address bar with
breadcrumbs, the command bar, the navigation pane, Home (Quick access, Recent), This PC (folders,
drives), the details pane.

- **Icons:** UI glyphs are Lumen's own (`assets/icons`); files, folders and applications come from
  the user's icon theme, by the names the services give (see `src/Explorer.cpp` `fileIcon`).
- **Questions inside the window:** conflicts of a copy (replace or merge, skip, keep both, for all),
  deleting from the Recycle Bin for good, Open with.
- **Bookmarks by dragging:** a folder (or several) dragged from the folder view, or a tile of
  Home and This PC (folders, drives), onto the Bookmarks of the navigation pane is pinned where the
  line shows (a standard place shown in Places already needs none: the card says so); a bookmark dragged along them
  moves there; a folder that is a bookmark already moves instead of being added twice. An internal
  drag (`qml/FolderDrag.qml`), what a drop does in `src/BookmarkDrop`; the Bookmarks also take
  text/uri-list, so a drag from another program (and out of this one) can come later.
- **Clipboard:** the system one, with KDE's and GNOME's formats for cut files, so a copy here
  pastes in Dolphin or Nautilus and back.

## Trying it from a build

```bash
cd <worktree> && (env -u MAIA_SESSION_SOCKET build-claude/cargo/debug/maia-apps-service & build-claude/cargo/debug/maia-files-service & sleep 1; LD_LIBRARY_PATH=build-claude/bin QML_IMPORT_PATH=build-claude/qml MAIA_FRONTENDS_PATH=Maia/frontends build-claude/bin/maia-files-app; kill $(jobs -p))
```

`--screenshot <file.png> [--delay <ms>]` saves the first window and exits (offscreen works for
layout; icons only on a real compositor).
