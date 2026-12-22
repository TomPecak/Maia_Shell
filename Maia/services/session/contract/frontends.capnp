@0xde677651f121c3f5;

# Contract of the frontends of a Maia session (maia.frontends, version 1).
#
# A frontend is a shell of Maia (Lumen, Maia, Ubuntu 24.04, …): a directory with a metadata.json
# (KDE's KPlugin format) and the QML of its shell. The session service (service/,
# maia-session-service) knows the frontends installed, runs the shell of the active one and
# switches to another one. Settings pages and shells (the Maia.Frontends QML module, frontends/)
# use it over its own Unix socket:
#   $MAIA_FRONTENDS_SOCKET
# which every process of the session gets in its environment (by default
# $XDG_RUNTIME_DIR/maia/frontends-$XDG_SESSION_ID.sock).
#
# One shell process is one frontend for its whole life. A switch starts the shell of the new
# frontend next to the running one; once the new shell says it is on screen (shown), the old one is
# ended and the new frontend is the active one, remembered for the next login. A new shell that
# ends or does not show itself in time is ended, and the old one stays: a switch never leaves the
# session without a shell.
#
# Rules:
# - A frontend is named by its id, the KPlugin.Id of its metadata.json ("org.maia.lumen"), the same
#   on every machine and across versions.
# - watch() sends the whole state at once and again after every change, while the client keeps
#   the Subscription.
# - Results that the user has to see are values (Result), not exceptions; texts for people are
#   not part of the contract.

using Cxx = import "/capnp/c++.capnp";
$Cxx.namespace("MaiaFrontends::Contract");

enum ErrorCode {
  none @0;
  notFound @1;            # no frontend of that id is installed
  busy @2;                # the session is not running, or another switch is under way
  failed @3;              # the new shell ended or did not show itself in time (session.toml's
                          # switch_timeout, 60 s); the old one stays
}

struct Result {
  error @0 :ErrorCode;    # none = success
  message @1 :Text;       # technical detail for logs
}

struct Frontend {
  id @0 :Text;            # KPlugin.Id: "org.maia.lumen"
  name @1 :Text;          # KPlugin.Name, in the session's language
  description @2 :Text;   # KPlugin.Description, in the session's language
  icon @3 :Text;          # KPlugin.Icon: an icon name, or an absolute path ("" none)
  preview @4 :Text;       # X-Maia-Preview: an absolute path of a picture of it ("" none)
  # KPlugin.FormFactors: the devices it is made for ("desktop", "tablet", "handset", "tv", "watch")
  formFactors @5 :List(Text);
  version @6 :Text;       # KPlugin.Version
  directory @7 :Text;     # its directory, the root of its QML module
}

enum Phase {
  none @0;                # the session runs no shell (none in session.toml, or left out)
  starting @1;            # the shell of `active` starts (the session's start, or after a crash)
  running @2;             # the shell of `active` is on screen
  switching @3;           # the shell of `pending` starts next to the one of `active`
}

struct State {
  frontends @0 :List(Frontend);   # the installed ones, by name
  active @1 :Text;                # the frontend of the shell that runs (or starts)
  pending @2 :Text;               # switching: the frontend replacing it ("" otherwise)
  phase @3 :Phase;
}

interface Listener {
  changed @0 (state :State);
}

# Released by the client: no more changed() calls
interface Subscription {}

interface FrontendsService {
  watch @0 (listener :Listener) -> (subscription :Subscription);

  # The user's choice: answered once the new shell is on screen (or the switch failed). The
  # shell that asked may be ended before the answer: the state tells the rest.
  switchTo @1 (id :Text) -> (result :Result);

  # Called by a shell process the session started (appMaiaServer), once its frontend is on screen:
  # its first frames are drawn. frontend: its MAIA_FRONTEND; pid: its own process id, the shell's or
  # one of the shell's own processes (a frontend may draw in client processes of the shell).
  shown @2 (frontend :Text, pid :UInt32) -> ();
}
