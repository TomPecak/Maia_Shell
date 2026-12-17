# KDE output protocols

KWin's own protocols for the screens, as `src/kde_protocols.rs` generates them (wayland-scanner):

- `kde-output-device-v2.xml`: the screens, their modes and state;
- `kde-output-management-v2.xml`: a configuration of the screens, applied at once;
- `kde-output-order-v1.xml`: the order of the screens (the first is the primary one).

From [plasma-wayland-protocols](https://invent.kde.org/libraries/plasma-wayland-protocols),
commit `c5ac4db818f4a575a6ccfe0065b73ecfaba6e93e` (2026-09-24), unchanged; MIT-CMU (each file's
`<copyright>`).

Why not the `wayland-protocols-plasma` crate: its files are older (kde_output_device_v2 version 11)
than KWin 6.6 (version 20), and KWin sends some events whatever version a client bound (a mode's
`flags`, since 19): a client generated from the old files cannot read them and loses the connection.
Newer files only add events, so a newer copy than the compositor's is safe; update these when
KWin's versions pass theirs.
