@0x8841084b7b32462b;

# Contract of the Maia displays service (maia.displays, version 1).
#
# The service (service/, Rust, maia-displays-service) is the process of a Maia session that knows
# the screens: which are connected, how they are arranged (positions, modes, scales, rotations) and
# which one is the primary screen, the one the shell puts its dock, panels and control center on.
# It remembers a layout per set of screens (the screens connected together) and applies it when
# that set comes back; a set seen for the first time gets a default layout. Shells, Maia Settings
# and apps (qml/, the Maia.Displays QML module) use it through this contract, over the Unix socket
#   $XDG_RUNTIME_DIR/maia/displays-$WAYLAND_DISPLAY.sock
#
# The compositor does the work: under wlroots compositors (Wayfire) the service talks
# wlr-output-management-unstable-v1; under KWin KDE's output protocols. KWin remembers the layouts
# per set and the primary screen itself: there the service imposes no default and stores nothing,
# it shows the screens as KWin has them and hands it what a client applies.
#
# Rules:
# - A screen is identified by `id`: its make, model and serial number from EDID, and its connector
#   when the serial is missing ("Dell Inc. DELL U2725QE 29JM934", "BOE 0x0A7C eDP-1"). The same
#   monitor has the same id on every connector; the connector itself is `name` ("DP-1").
# - watch() sends the whole state at once and again after every change (it is small and changes
#   seldom), as long as the client keeps the returned Subscription.
# - Positions and sizes are in the compositor's logical pixels (after the scale), modes in physical
#   pixels; refresh rates in mHz.
# - Results the user has to see are values (Result), not exceptions.

using Cxx = import "/capnp/c++.capnp";
$Cxx.namespace("MaiaDisplays::Contract");

enum ErrorCode {
  none @0;
  notFound @1;            # no such screen (any more)
  invalidArgument @2;     # e.g. no screen enabled, a mode the screen does not have, a scale <= 0
  notSupported @3;        # the compositor does not let the service configure the screens
  unavailable @4;         # the compositor connection is gone
  failed @5;              # the compositor refused the layout; message has its words (for logs)
  cancelled @6;           # the screens changed meanwhile (a monitor came or went): ask again
}

struct Result {
  error @0 :ErrorCode;
  message @1 :Text;
}

enum Transform {
  normal @0;
  rotate90 @1;
  rotate180 @2;
  rotate270 @3;
  flipped @4;
  flipped90 @5;
  flipped180 @6;
  flipped270 @7;
}

struct Mode {
  width @0 :UInt32;       # physical pixels
  height @1 :UInt32;
  refresh @2 :UInt32;     # mHz, 0 when unknown
  preferred @3 :Bool;
}

struct Output {
  id @0 :Text;            # the screen (see the rules)
  name @1 :Text;          # its connector: "DP-1", "eDP-1"
  description @2 :Text;   # the compositor's words for it
  make @3 :Text;
  model @4 :Text;
  serial @5 :Text;
  builtIn @6 :Bool;       # a laptop's or a tablet's own panel (eDP, LVDS, DSI)
  physicalWidth @7 :UInt32;   # millimetres, 0 when unknown (projectors)
  physicalHeight @8 :UInt32;
  modes @9 :List(Mode);
  enabled @10 :Bool;
  currentMode @11 :Int32; # index into modes, -1 when disabled or a custom mode
  x @12 :Int32;           # logical position
  y @13 :Int32;
  scale @14 :Float64;
  transform @15 :Transform;
}

# How the screens of the current set are to be arranged
struct OutputConfig {
  id @0 :Text;
  enabled @1 :Bool;
  mode @2 :Mode;          # one of the screen's modes (width, height, refresh; `preferred` unused)
  x @3 :Int32;
  y @4 :Int32;
  scale @5 :Float64;
  transform @6 :Transform;
}

struct Layout {
  primary @0 :Text;       # the id of the primary screen; an enabled one
  outputs @1 :List(OutputConfig);   # every screen of the current set
}

struct State {
  available @0 :Bool;     # the compositor connection works
  backend @1 :Text;       # "wlr", "kde" (KWin), "fake", "fake-kde", "none" (nothing to configure)
  canConfigure @2 :Bool;  # apply() and setPrimary() work
  outputs @3 :List(Output);   # the connected screens, ordered by position (left to right)
  primary @4 :Text;       # the primary screen's id ("" when none is connected)
  remembered @5 :Bool;    # the current set has a layout the user chose (not the default); always
                          # under KWin, which keeps its layouts itself
}

interface DisplaysListener {
  changed @0 (state :State);
}

interface Subscription {}

interface DisplaysService {
  info @0 () -> (backend :Text, serviceVersion :Text);

  watch @1 (listener :DisplaysListener) -> (subscription :Subscription);

  # Arranges the screens; once the compositor took it, the layout is remembered for this set of
  # screens. testOnly: only asks the compositor whether it would take it.
  apply @2 (layout :Layout, testOnly :Bool) -> (result :Result);

  # Makes a screen the primary one (remembered for this set)
  setPrimary @3 (id :Text) -> (result :Result);
}
