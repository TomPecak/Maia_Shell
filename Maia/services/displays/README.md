# Displays

The screens of a Maia session: which are connected, how they are arranged and which one is the
primary screen (where the shell puts its dock, panels and control center).

| Part | What it is |
|---|---|
| `contract/displays.capnp` | The contract: the state (screens, primary, whether the layout is remembered), `apply` (or test) a layout, `setPrimary` |
| `service/` | `maia-displays-service` (Rust): one abstraction over the compositors' screens: wlroots ones (Wayfire, Sway) through wlr-output-management, KWin through KDE's output protocols; under wlroots a layout per set of screens in `maia-displays-service.json` and the default layout for a new set |
| `qml/` | `Maia.Displays` (C++): the screens and the primary one for the shells, an editable layout for Maia Settings |

**Sets and layouts.** A screen's id is its make, model and serial (EDID); the connector joins it when
the serial is missing. The ids of the screens connected together are a *set*; the layout the user
applied for a set is remembered and applied again when the set comes back (a monitor plugged in, a
laptop docked). A new set gets the default: an external monitor primary (the largest), else the
built-in panel; the preferred modes; a scale from the density, by how far the eyes are (about 110
logical dpi on a monitor, 135 on a laptop's panel, 35 on a TV, a screen over 50 cm tall), to the
nearest quarter; 100 % below 120 % (a slight scaling only blurs), with no size or a misreported one,
and never fewer than 800 logical pixels either way (a 27" 4K monitor 150 %, a 14" full HD panel
100 %, a 24" 4K 175 %, a 55" 4K TV 225 %); the primary screen at 0,0 and the others to its
right.

**KWin.** KWin has protocols of its own (`kde_output_device_v2`, `kde_output_management_v2`,
`kde_output_order_v1`, copied in `service/protocols/`, see its README) and remembers the layouts per
set of screens itself (`kwinoutputconfig.json`, the same file Plasma uses), the primary screen being
the first in its order. The service leaves that to KWin: it shows the screens as KWin has them,
hands it what the user applies (the primary screen as the order), and stores nothing; no default
layout is imposed. The backend is chosen at start (`MAIA_DISPLAYS_BACKEND=auto`: KDE's protocols,
else wlroots'; `kde` or `wlr` to force one); a compositor with neither leaves nothing to configure.

**Trying it.** `MAIA_DISPLAYS_BACKEND=fake` simulates a laptop with a 4K monitor as a wlroots
compositor, `fake-kde` the same as KWin (`MAIA_DISPLAYS_FAKE=laptop`, `monitor` or
`laptop+monitor`). `cargo test` runs the decisions, the file, and the service over its socket with
the fake machine (both kinds), Wayfire headless and KWin's virtual backend (two screens each;
skipped when the compositor is missing; KWin without a session bus, its settings in the test's
directory).
