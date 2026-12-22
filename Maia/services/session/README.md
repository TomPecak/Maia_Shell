# maia-session-service

The main process of a Maia session. The session script (`run_maia_kwin.sh`, `run_maia_wayfire.sh`)
prepares the environment and ends with `exec` into it; the service then:

1. starts the compositor and waits until it reports its display (the ready helper),
2. starts the processes of `session.toml` in their order: kglobalacceld (Wayfire), KDE's units,
   Maia's services, the shell (`appMaiaServer`),
3. starts a child that ended again after a wait (1 s, doubling up to 30 s), gives up after the
   limits of `session.toml` (the shell: 5 crashes in 2 minutes end the session),
4. ends the session in order when asked (logout, reboot, power off), on SIGTERM / SIGHUP, on a
   shutdown from outside, or when the compositor ended: the shell first, then the other children,
   KDE's units, the compositor last.

It is the only part of Maia that talks to systemd-logind (power off, reboot, sleep, what the system
offers), and it runs the shell of the active frontend and switches to another one (below). Shells
and apps reach it over Cap'n Proto through the `Maia.Session`, `Maia.Autostart` and
`Maia.Frontends` QML modules.

```
SDDM
 └─ run_maia_kwin.sh / run_maia_wayfire.sh            (bash: the environment, dbus-run-session)
     └─ exec maia-session-service --compositor kwin|wayfire
         ├─ kwin_wayland_wrapper --xwayland "<ready helper>"   or   wayfire -c ~/.config/maia/<v>/wayfire.ini
         │      └─ maia-session-service --compositor-ready     (reports WAYLAND_DISPLAY, DISPLAY, …)
         ├─ kglobalacceld                                (Wayfire only)
         ├─ systemctl --user start plasma-kwallet-pam, -polkit-agent, -powerdevil, -kaccess
         ├─ maia-windows-service, maia-network-service, maia-appearance-service (KWin only)
         └─ appMaiaServer                                (started again after a crash)
```

| Directory | What it is |
|---|---|
| `contract/session.capnp` | The contract: state, what the system offers, the children; logout, reboot, power off, sleep, restartChild |
| `service/` | The service (Rust): `session.rs` the event loop, `manifest.rs` session.toml, `policy.rs` restarts, `procs.rs` processes, `power.rs` logind, `rpc.rs` Cap'n Proto, `ready.rs` the ready helper |
| `contract/autostart.capnp` | The autostart's settings, on a socket of their own: the entries, setEnabled, addApplication, remove |
| `service/` (autostart) | `autostart.rs` the entries and their changes, `autostart_rpc.rs` its Cap'n Proto and the inotify watch |
| `contract/frontends.capnp` | The frontends, on a socket of their own: the installed ones, the active one, the phase; switchTo, shown |
| `service/` (frontends) | `frontends.rs` the frontends' metadata, the user's choice (maia-session-service.json), the one a session starts with; `frontends_rpc.rs` its Cap'n Proto; the switch in `session.rs` |
| `qml/` | The QML module `Maia.Session`: `Session` (singleton), `SessionChildrenModel` |
| `frontends/` | The QML module `Maia.Frontends`: `Frontends` (singleton), `FrontendsModel`; `reportShown` for the shell |
| `autostart/` | The QML module `Maia.Autostart`: `Autostart` (singleton), `AutostartModel`; Maia Settings › Startup Apps |
| `../../DeployFiles/etc/maia/session.toml` | What a session runs; installed to `<prefix>/etc/maia/session.toml`, one per Maia version |

## The ready helper

The services and the shell need `WAYLAND_DISPLAY` and `DISPLAY`, and the compositor chooses them
(KWin's wrapper takes a free socket, Wayfire has no option for it). So the compositor starts
`maia-session-service --compositor-ready`, which inherits its environment, hands the display to the
service through `$MAIA_SESSION_SOCKET` and ends:

- KWin: as an application on its command line (`ready = "argument"` in session.toml). Unlike
  `--exit-with-session`, its end does not end KWin; after a crash KWin's wrapper starts KWin again on
  the same sockets, and the helper reports again (noted in the log).
- Wayfire: from `[autostart]` (`ready = "autostart"`): the template has `maia = "$MAIA_SESSION_SCRIPT"`,
  and the service sets `MAIA_SESSION_SCRIPT` to the helper.

No report within `ready_timeout` (20 s): the session ends with a message in the log.

## Processes

- Every child runs in its own process group and gets SIGTERM when the service dies
  (`PR_SET_PDEATHSIG`): nothing outlives the session.
- The service is a child subreaper: processes orphaned inside the session (Wayfire's autostart forks
  twice; applications started by maia-windows-service) are reaped by it and ended with the session.
- The output of every child goes to the session log line by line, with its name in front:
  `[maia-network-service] …`. The log stays where the session script puts it,
  `~/maia_<v>_kwin_session.log` (or `_wayfire_`); appMaiaServer also writes `~/maia_<v>_server.log`.
- Display variables (`WAYLAND_DISPLAY`, `DISPLAY`, `XAUTHORITY`, `WAYFIRE_SOCKET`) reach the children
  only from the compositor's report, never from the service's own environment (in a nested session
  that is the outer session's). They and the session's variables are exported to D-Bus activation
  (and to systemd --user, outside test mode) before anything else starts.

## Applications

The session starts the user's applications; maia-apps-service only decides what to start
(desktop entries, Exec= with the files, the terminal) and asks for it with `startApp`:

```text
  file manager ──Apps.open(file)──► maia-apps-service ──startApp(id, command, token)──► maia-session-service
                                    (what opens it)                                     (starts it, keeps it)
```

- An application runs in the session's environment (its display, `MAIA_SESSION_SOCKET`) with the
  token of the click on top (`XDG_ACTIVATION_TOKEN`, `DESKTOP_STARTUP_ID`), in its own process group,
  its output discarded (applications write a lot that is of no use in the session's log).
- `watchApps` lists the running ones (instance, desktop entry id, pid, start) and every start and end.
  An application that hands its files to one already running ends at once: its instance ends.
- They are asked to end first when the session ends (below); `startApp` is `busy` while the session
  is not running.

## Autostart

Once the session runs, the service starts the user's autostart entries, as the XDG Autostart
Specification has them: the `.desktop` files of `~/.config/autostart` and of `/etc/xdg/autostart`
(`$XDG_CONFIG_HOME`, `$XDG_CONFIG_DIRS`), a user's file hiding the system's of the same name.

- An entry starts when it is not `Hidden`, not `X-GNOME-Autostart-enabled=false`, meant for this
  desktop (`OnlyShowIn`/`NotShowIn` against `XDG_CURRENT_DESKTOP`), its `TryExec` is installed, KDE's
  `X-KDE-autostart-condition` setting is on, and it is not `Terminal=true`. `X-GNOME-Autostart-Delay`
  waits (at most 60 s).
- They start as applications (`startApp`: their own session, ended at logout).
- The session says it is KDE (`XDG_CURRENT_DESKTOP=KDE`), so Plasma's own entries would apply:
  `[autostart] skip` in session.toml lists the ones never started (plasmashell, Plasma's session
  restore, kglobalacceld, the global menu proxy). The entries of KDE's units (`autostart` of a
  kde-service) are left to the units. Both count as parts of the session: not offered for changes.
- Each entry is an application or a background service (`NoDisplay=true`, or a system entry with no
  application of the menus behind it): Startup Apps shows the applications and folds the services.
- `maia-session-service --autostart` lists every entry, whether a session would start it, and its kind.
- Test mode (`MAIA_SESSION_TEST=1`, the nested session) starts none, unless
  `MAIA_SESSION_AUTOSTART=1`.

Settings (Maia Settings › Startup Apps, through `Maia.Autostart`) go over `contract/autostart.capnp`
on a socket of their own (`MAIA_AUTOSTART_SOCKET`), not the session's control. The service follows
the directories with inotify (no polling; a missing one through its parent): a change by another
program reaches the listeners 200 ms later, when the list changed. Changes are written to the
user's directory only, so KDE and GNOME read the same choices: a system entry is turned off by the
user's copy with `Hidden=true`; the user's own entries can be removed. They apply from the next
login.

## Frontends

A frontend is a directory with a `metadata.json` in KDE's KPlugin format and the QML of its shell:

```json
{ "KPlugin": { "Id": "org.maia.lumen", "Name": "Lumen", "Description": "…", "Icon": "…",
               "Version": "0.2.0", "FormFactors": ["desktop"] },
  "X-Maia-Entry": "shell/Main.qml", "X-Maia-Preview": "assets/preview.png" }
```

- The frontends are the ones of `[frontends] directories` in session.toml (`<prefix>/frontends`, or
  `$MAIA_FRONTENDS_PATH`), by name; an earlier directory hides a frontend of the same id in a later
  one. A broken `metadata.json` is said in the log, and that directory is no frontend.
- The session starts with the user's choice (`$MAIA_CONFIG_DIR/maia-session-service.json`, the
  service's own settings file: `{ "frontend": "org.maia.maia" }`), else session.toml's `default`
  (Lumen), else the first one.
- The shell (the process of kind `shell`) gets `MAIA_FRONTEND` (the id), `MAIA_FRONTEND_DIR` and
  `MAIA_FRONTEND_ENTRY` (the QML file). appMaiaServer loads that file for its whole life and says
  when it is on screen (`shown`): once its visible root windows drew their first frame, or, for a
  frontend whose windows are client processes of the shell (Maia), once one of them did.
- **A switch** (`switchTo`, e.g. a frontends menu through `Frontends.switchTo`): the shell of the
  new frontend starts next to the running one (phase `switching`). Once it is on screen, the old
  shell is ended (SIGTERM, then SIGKILL to its group), the new frontend is the active one and is
  remembered for the next login; the answer comes then. A new shell that ends, or does not show
  itself within `switch_timeout` (60 s), is ended and the old one stays: the answer is `failed`.
  One switch at a time (`busy`). A shell that crashes later starts again with the active frontend.
- The new shell takes over the D-Bus names of the old one (`org.maia.WindowManagerX11Service`,
  `com.maia.LocaleSettings`), which still runs during the switch.
- Running the shell by hand (a debugger, `run_maia_nested_wayland.sh --compositor-only`): set
  `MAIA_FRONTEND_ENTRY` to a frontend's `shell/Main.qml` and `MAIA_FRONTEND` to its id.

## Ending

- **Logout:** the answer comes at once; then the applications (SIGTERM to their groups, 3 s, then
  SIGKILL), the shell (SIGTERM, SIGKILL to its group after its
  `stop_timeout`), the other children together, KDE's units (`systemctl --user stop`), what else lives
  under the service, the compositor; the service exits with 0.
- **Reboot, power off:** logind is asked first, while the compositor and the polkit agent run (with
  another user logged in, polkit asks for the administrator's password). Refused or cancelled: the
  session goes on and the client gets `notAllowed`. Accepted: the session ends as for a logout.
- **Suspend, hibernate:** only logind; `PrepareForSleep` turns the state into `sleeping` and back.
- A second SIGTERM or SIGINT while ending kills everything at once.

## Environment

| Variable | |
|---|---|
| `MAIA_SESSION_MANIFEST` | session.toml to read (default `<prefix>/etc/maia/session.toml`) |
| `MAIA_SESSION_SOCKET` | the socket (default `$XDG_RUNTIME_DIR/maia/session-$XDG_SESSION_ID.sock`); every child gets it |
| `MAIA_AUTOSTART_SOCKET` | the autostart's socket (default next to the session's: `autostart-$XDG_SESSION_ID.sock`); every child gets it |
| `MAIA_FRONTENDS_SOCKET` | the frontends' socket (default next to the session's: `frontends-$XDG_SESSION_ID.sock`); every child gets it |
| `MAIA_SESSION_AUTOSTART=1` | the autostart entries start also in test mode (a test with its own XDG directories) |
| `MAIA_SESSION_BACKEND` | `logind` (default) or `fake`: power actions only logged, nothing reaches the machine |
| `MAIA_SESSION_FAKE_LOGIND=deny` | the fake refuses every action (a cancelled password dialog) |
| `MAIA_SESSION_TEST=1` | next to a real session: no systemd --user units, no export to systemd |
| `MAIA_PREFIX`, `MAIA_VERSION`, `MAIA_CONFIG_DIR` | for session.toml; set by the session script, derived when unset |

`--without <name>` leaves a process of session.toml out (`run_maia_nested_wayland.sh --compositor-only`
runs the session without the shell, to start it from a debugger).

## Tests

- `cargo test` in `service/`: session.toml (also the installed one), the restart waits and limits,
  and the service as a program with a fake compositor, fake processes and the fake logind
  (`tests/service.rs`): the order of the start and the end, the environment, a restarted service,
  a shell that keeps crashing, power off accepted and refused, a compositor that never reports,
  a process that ignores SIGTERM, SIGTERM, nothing left after the service is killed; the autostart:
  what starts at login, the contract's changes, inotify, a directory made later.
- `tst_session` (CTest `maia-session-qml`): `Maia.Session` against the real service.
- `tst_autostart` (CTest `maia-autostart-qml`): `Maia.Autostart` against the real service: a switch
  shown at once and never flickering back, JavaScript callbacks, rows changed one by one.
- `cargo test` (frontends): the metadata (also of Maia's own frontends), broken metadata, the
  directories, the starting frontend, the settings file; the service with a fake shell: a switch,
  busy, a new shell that crashes or never shows itself, a crash after a switch, the chosen
  frontend at the start.
- `tst_frontends` (CTest `maia-frontends-qml`): `Maia.Frontends` against the real service, with the
  test program itself as the shell saying it is on screen through the module: the frontends, a
  switch from JavaScript, a shell that never shows itself, no service.
- Maia Settings' page tests (`maia-settings-pages`): the Startup Apps page next to the real session
  and apps services.
- A nested session: `run_maia_nested_wayland.sh` (compositor `kwin-nested`, fake logind, its own
  D-Bus); kill appMaiaServer and watch it come back with the windows still open.
