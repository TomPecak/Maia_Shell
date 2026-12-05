# Wayfire plugins of the Maia (Wayfire) session

| Directory | Plugin | What it does |
|---|---|---|
| `aurorae/` | `aurorae` | KDE's Aurorae window decorations (SVG themes: the frontends' Se7enAero, XBoomer) in place of Wayfire's `decoration`, 1:1 with KWin |
| `plasma-window-management/` | `plasma-window-management` | KDE's window list protocol (`org_kde_plasma_window_management`), so `maia-windows-service` and the taskbars work under Wayfire as under KWin |

Both target Wayfire 0.10 (Ubuntu 26.04). Each is a meson project of its own, with its README,
ARCHITECTURE.md, unit tests and an end-to-end test in a headless Wayfire
(`tests/integration/run.py`). They came from the `TEST` repository (2026-12-05).

## In Maia

`CMakeLists.txt` builds them with Maia (meson and ninja in the build directory) and installs them
under its prefix, not into Wayfire's directory:

```
<prefix>/lib/wayfire/libaurorae.so, libplasma-window-management.so
<prefix>/share/wayfire/metadata/aurorae.xml, plasma-window-management.xml
```

session.toml starts Wayfire with `WAYFIRE_PLUGIN_PATH` and `WAYFIRE_PLUGIN_XML_PATH` pointing
there: Wayfire looks there first, then in its own directories, so a copy installed system-wide
(an older build) does not count. Build dependencies: meson, ninja, wayfire-dev, libglm-dev,
librsvg2-dev (README of the repository); without them the plugins are left out with a warning
(`MAIA_WAYFIRE_PLUGINS=OFF` leaves them out on purpose).

## Tests (ctest)

- `maia-wayfire-aurorae`, `maia-wayfire-plasma-window-management`: their unit tests (`meson test`).
- `maia-wayfire-aurorae-Se7enAero`, `-XBoomer`: decorations in a headless Wayfire with Lumen's and
  XPLuna's themes (buttons, title bar, drag, resize, fullscreen).
- `maia-wayfire-plasma-window-management-wayfire`: the window list and every action of the
  protocol in a headless Wayfire (45 checks).

The end-to-end tests need `wayfire` and `foot`; they run without the MAIA_* variables of a session.
