# GUI tests of the frontends

The application menus as they really run: headless Wayfire on the GPU, a D-Bus and a home of their
own (fake applications next to the system's), the apps service, the frontend's file through the
build's `appMaiaServer`, real input through Wayfire's `stipc`.

```bash
Maia/frontends/tests/gui/run.py lumen     # Lumen's start menu
Maia/frontends/tests/gui/run.py maia      # Maia's App Library
Maia/frontends/tests/gui/run.py ubuntu    # Ubuntu 24.04's launcher and dock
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
- the favourites (Ubuntu's dock, XPLuna's start menu): taken over from the Exec= lines of an old
  `maia.conf` at the service's first start, added and removed through `FavoritesModel`;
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
