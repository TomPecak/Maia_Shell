# Displays

The screens of a Maia session: which are connected, how they are arranged and which one is the
primary screen (where the shell puts its dock, panels and control center).

| Part | What it is |
|---|---|
| `contract/displays.capnp` | The contract: the state (screens, primary, whether the layout is remembered), `apply` (or test) a layout, `setPrimary` |
| `service/` | `maia-displays-service` (Rust): the compositor's screens through wlr-output-management (Wayfire), a layout per set of screens in `maia-displays-service.json`, the default layout for a new set |
| `qml/` | `Maia.Displays` (C++): the screens and the primary one for the shells, an editable layout for Maia Settings |

**Sets and layouts.** A screen's id is its make, model and serial (EDID); the connector joins it when
the serial is missing. The ids of the screens connected together are a *set*; the layout the user
applied for a set is remembered and applied again when the set comes back (a monitor plugged in, a
laptop docked). A new set gets the default: an external monitor primary (the largest), else the
built-in panel; the preferred modes; a scale from the density (about 110 logical dpi on a monitor,
135 on a laptop's panel, rounded down to a quarter); the primary screen at 0,0 and the others to its
right.

**KWin.** KWin does not offer wlr-output-management: its screens are KDE's (KScreen), and the
service has nothing to configure there (the session starts it only under Wayfire).

**Trying it.** `MAIA_DISPLAYS_BACKEND=fake` simulates a laptop with a 4K monitor
(`MAIA_DISPLAYS_FAKE=laptop`, `monitor` or `laptop+monitor`). `cargo test` runs the decisions, the
file, and the service over its socket with the fake machine and with Wayfire headless (two screens;
skipped without wayfire).
