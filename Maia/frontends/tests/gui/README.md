# GUI tests of the frontends

The application menus as they really run: headless Wayfire on the GPU, a D-Bus and a home of their
own (fake applications next to the system's), the apps service, the frontend's file through the
build's `appMaiaServer`, real input through Wayfire's `stipc`.

```bash
Maia/frontends/tests/gui/run.py lumen     # Lumen's start menu
Maia/frontends/tests/gui/run.py lumen-pins  # Lumen's pinned applications, with real windows
Maia/frontends/tests/gui/run.py lumen-timer # Lumen's kitchen timer: its layer
Maia/frontends/tests/gui/run.py maia      # Maia's App Library
Maia/frontends/tests/gui/run.py maia-pins  # Maia's dock with its pinned applications, with real windows
Maia/frontends/tests/gui/run.py maia-widgets # Maia's widgets: the clock's styles and materials, light and dark
Maia/frontends/tests/gui/run.py lumen-screens # Lumen on two screens, with the displays service
Maia/frontends/tests/gui/run.py maia-screens  # Maia (its bottom and top layers) on two screens
Maia/frontends/tests/gui/run.py ubuntu    # Ubuntu 24.04's launcher and dock, with real windows
Maia/frontends/tests/gui/run.py xpluna    # XPLuna's start menu
```

Options: `--build DIR` (default `build-claude`), `--scenario FILE` (another scenario, e.g. to
measure one thing), `--keep` (leave the processes running). Results (logs, screenshots):
`<build>/gui-tests/<frontend>/`.

What they check:

- what the menus show: every application, the best matches of a search first, "zolw" finds
  "Żółw", the generic name is searched, only the rows in sight are built;
- what they start: Enter and a click start the application through the apps service, with an
  activation token from the compositor;
- the dock of Ubuntu 24.04 (`ubuntu`; Ubuntu's own list "dock"), as GNOME's dash: the pinned
  applications and the running ones in one column; a pinned application started from it gets its
  window on its button, in place, with a running dot; pinned ("Pin to Dash") at the end of the
  pinned ones and saved; unpinned while it runs its button stays after the pinned ones, unpinned
  and not running it goes. With real windows, as `lumen-pins`;
- the start menu's pinned applications (XPLuna; its own list "startMenu"): a list saved empty
  stays empty, then pinned and unpinned, started from there, saved in XPLuna's list;
- the pinned applications (Lumen, `lumen-pins`): the taskbar shows the user's pinned list; a
  pinned application started from it gets its window on its own button, in place; the button's
  menu unpins it and closes its window (the button stays, not running); the start menu's menu
  unpins from Start, pins to the taskbar and to Start; the service saves each change. With real
  windows: the window service, Maia's Wayfire plugin `plasma-window-management` from the build, foot
  for the window of a fake application;
- the kitchen timer (Lumen, `lumen-timer`): set, counting and paused it lies on the widgets' layer
  (bottom, under the windows); its alarm comes up over them (top) and goes back when stopped or
  when time is added (the layer as Wayfire reports it);
- two screens (`lumen-screens`, `maia-screens`): Wayfire with HEADLESS-1 (1280x800) and HEADLESS-2
  (1920x1080) and the displays service, which makes the larger one primary; every surface of the
  shell is on the primary screen, a wallpaper on each; another primary screen chosen moves them all
  (and a flyout opens there); a third screen plugged in through Wayfire's IPC gets a wallpaper only,
  and unplugged the primary screen chosen for two screens comes back (the surfaces' outputs as
  Wayfire reports them);
- the widgets (Maia, `maia-widgets`): the clock in the top right corner, one unit of the grid, in
  each style and material, light and dark (screenshots in the results to look at); under the pointer
  its buttons switch to the next style (the wide one takes two units) and the next material, without
  a missed frame;
- the dock's pinned applications (Maia, `maia-pins`; Maia's own list "dock", apart from Lumen's
  taskbar): a pinned application started from the dock gets its window on its button, in place;
  dragging along the dock pins in another place; the menu removes it from the dock and closes its
  window; the App Library's menu keeps an application in the dock. The dock lies in a layer surface
  as in the session (a normal window would be in the window list and take the focus at a click);
- the frames: opening again, switching pages, scrolling, typing, hovering and the animations
  after a start miss no frame (none over 28 ms: at 60 Hz a frame takes 16.7 ms, a missed one about
  33; less is the jitter of the headless compositor). What happens once per process (the
  window's first frame, the first icons, the first texts laid out) is reported as `INFO`.

How: `run.py` copies the frontend, puts the tested file (`lumen_start_menu.qml`,
`maia_app_library.qml`, `ubuntu_launcher_dock.qml`, `xpluna_start_menu.qml`) into its `shell/` and
starts it. The file reads commands from a file
(`driver.js`: show, state, record and stop frame times, scroll, screenshot) and answers on stderr;
the frame times come from a `FrameAnimation`. The scenarios (`scenario_*.py`) send input and
commands and check the answers.

Safe next to a running Maia session: no `MAIA_*` variable reaches a process, the runtime directory
is `/run/user/<uid>/mgui`, only the processes started here are stopped. Only the fake applications
are ever started.

Needs: `wayfire` with the plugins `ipc`, `ipc-rules`, `stipc`, `xdg-activation`; a build with
`appMaiaServer`, the QML modules (`<build>/qml`) and `maia-apps-service`.
