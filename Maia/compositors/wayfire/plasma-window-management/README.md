# wayfire-plasma-window-management

A [Wayfire](https://wayfire.org) plugin that implements KDE's window list protocol,
`org_kde_plasma_window_management` (from
[plasma-wayland-protocols](https://invent.kde.org/libraries/plasma-wayland-protocols)), the
protocol Plasma's task manager uses on KWin. With it, a task manager written for KWin works on
Wayfire unchanged — in particular Maia's `maia-windows-service`, and through it the taskbars and
docks of every Maia frontend (`Maia.Windows` `TasksModel`).

## What it does

| | |
|---|---|
| Window list | every mapped toplevel, with a stable uuid; announced, initial state, unmapped |
| Properties | title, app id, pid (the window's own process, Xwayland too), parent window, X11 resource name |
| State | active, minimized, maximized, fullscreen, keep above (wm-actions), on all workspaces (sticky), demands attention; capabilities (close, minimize, maximize, fullscreen, move, resize — no maximize/resize for fixed-size windows) |
| Actions | activate (also restores and switches workspace), minimize / restore, maximize / restore, fullscreen, keep above, on all workspaces, close, interactive move, interactive resize, send to output, minimize animation target (`set_minimized_geometry`) |
| Stacking order | on request (`get_stacking_order`), bottom to top |
| Access control | only the programs named in `allowed_clients` see the windows |

Not offered, on purpose (version 1): window **geometry** (watching it would mean work on every
frame of a drag; no Maia frontend uses it), **bitmap icons** (the protocol's format is a
serialized `QIcon`; icons come from the desktop entries anyway), **virtual desktops** and
**activities** (Wayfire's workspaces are a different model), **show desktop**, and
`stacking_order_changed_2` notifications. Their requests are accepted and do nothing, so clients
keep working.

## Light by design

- Event driven only: no timers, no polling, nothing per frame. Dragging or resizing a window
  sends nothing (the integration test checks it).
- No allowed client bound: no window is tracked, no signal connected.
- A property is sent only when it changed.
- The access check is one `readlink(/proc/<pid>/exe)`, once per client.

See [ARCHITECTURE.md](ARCHITECTURE.md) (in Polish) for the design.

## Requirements

Wayfire 0.10 (the `wayfire` package of Ubuntu 26.04) and:

```bash
sudo apt install wayfire-dev libwayland-bin meson ninja-build g++
```

A Wayfire plugin is built for one Wayfire version: rebuild it when Wayfire is updated.

## Build, test, install

```bash
meson setup build
ninja -C build
meson test -C build                 # unit tests (state mapping, access policy, strings)
tests/integration/run.py            # headless Wayfire + the test client (needs foot)
tests/integration/maia.py --service <prefix>/libexec/maia-windows-service \
    --qml-dir <prefix>/lib/x86_64-linux-gnu/qml   # with Maia's real service and TasksModel
sudo ninja -C build install
```

To try it without installing, point Wayfire at the build directory:

```bash
WAYFIRE_PLUGIN_PATH=$PWD/build WAYFIRE_PLUGIN_XML_PATH=$PWD/metadata wayfire
```

## Configuration

```ini
[core]
plugins = ... wm-actions move resize plasma-window-management ...

[plasma-window-management]
# Programs that may see and control the windows: an absolute path must be the executable,
# a bare name matches its file name
allowed_clients = maia-windows-service
# Development only: any program may use the protocol
check_permissions = true
```

`wm-actions` is needed for "keep above", `move` and `resize` for the interactive move and
resize.

## Behaviour notes

- **Interactive move** uses Wayfire's `move` plugin, which grabs the window at the position of
  the last button press. After "Move" in a taskbar menu the window first jumps so that this
  point is under the pointer, then follows the pointer until a click. KWin instead puts the
  pointer in the middle of the window.
- **Deactivating** a window (`set_state` with `active` cleared) does nothing: in Wayfire some
  other window would have to get the focus.
- Window uuids are `wayfire-<view id>`, unique while Wayfire runs.

## Files

| | |
|---|---|
| `src/core/` | pure logic, no Wayland or Wayfire: state bits, `set_state` requests, access policy, UTF-8 truncation |
| `src/protocol/` | the protocol objects (libwayland-server): the global and its clients, the window objects |
| `src/wayfire/` | Wayfire's side: views and their signals, window manager actions, the plugin |
| `proto/` | `plasma-window-management.xml` from plasma-wayland-protocols 1.23 (LGPL-2.1-or-later, KDE) |
| `metadata/` | the plugin's options for Wayfire |
| `tests/` | unit tests, `pwm-probe` (a protocol client printing JSON), the integration tests |

License: not chosen yet (the protocol file is KDE's, LGPL-2.1-or-later).
