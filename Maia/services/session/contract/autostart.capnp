@0x932b5e62319e13cf;

# Contract of the autostart of a Maia session (maia.autostart, version 1).
#
# The session service (service/, maia-session-service) starts the autostart entries of the XDG
# Autostart Specification once the session runs: the .desktop files of
#   $XDG_CONFIG_HOME/autostart (the user's, ~/.config/autostart)
#   $XDG_CONFIG_DIRS/*/autostart (the system's, /etc/xdg/autostart)
# a file of the user's directory hiding the system's file of the same name. This contract is how
# a settings page reads and changes that list (the Maia.Autostart QML module, autostart/), over
# its own Unix socket, separate from the session's control:
#   $MAIA_AUTOSTART_SOCKET
# which every process of the session gets in its environment (by default
# $XDG_RUNTIME_DIR/maia/autostart-$XDG_SESSION_ID.sock).
#
# Rules:
# - Changes are written to the user's directory only, as the specification has them, so other
#   desktops (KDE, GNOME) read the same choices: an entry of the system's directory is turned off
#   by a copy of it with Hidden=true, never removed.
# - A change applies from the next login; the entries that run now go on.
# - watch() sends the whole list at once and again after every change of the directories (an
#   installation, another program, this contract), while the client keeps the Subscription.
# - Results that the user has to see are values (Result), not exceptions; texts for people are
#   not part of the contract.

using Cxx = import "/capnp/c++.capnp";
$Cxx.namespace("MaiaAutostart::Contract");

enum ErrorCode {
  none @0;
  notFound @1;            # no entry or application of that id
  notAllowed @2;          # a system entry cannot be removed (only turned off); Maia's own entries are fixed
  failed @3;              # anything else (writing the file); Result.message has the detail (for logs)
}

struct Result {
  error @0 :ErrorCode;    # none = success
  message @1 :Text;       # technical detail for logs
}

enum Origin {
  system @0;              # only in the system's directory
  user @1;                # only in the user's directory (added by the user or a program)
  changed @2;             # the system's entry, overridden by the user's copy (e.g. turned off)
}

struct Entry {
  id @0 :Text;            # the file name: "xdg-user-dirs.desktop"
  name @1 :Text;          # Name=, in the session's language
  comment @2 :Text;       # Comment=
  icon @3 :Text;          # Icon=: a name of the icon theme or a path
  command @4 :Text;       # Exec=, for people who want to know what runs
  origin @5 :Origin;
  enabled @6 :Bool;       # starts at the next login (Hidden and X-GNOME-Autostart-enabled not false)
  # Whether it would start in this session at all: OnlyShowIn/NotShowIn allow this desktop
  # (XDG_CURRENT_DESKTOP) and TryExec's program is installed
  appliesHere @7 :Bool;
  # Maia starts it itself, as a part of the session (session.toml): it cannot be changed here
  partOfSession @8 :Bool;
  # A background service, not an application: NoDisplay=true (a daemon, a helper), or a system
  # entry with no application of the menus behind it. An application: the user's own entry, or one
  # of an application in the menus. A settings page shows the applications first.
  background @9 :Bool;
}

interface EntriesListener {
  # The whole list, sorted by name
  entries @0 (entries :List(Entry));
}

interface Subscription {}

interface Autostart {
  watch @0 (listener :EntriesListener) -> (subscription :Subscription);
  # On or off from the next login (a system entry: a copy of it with Hidden=true in the user's directory)
  setEnabled @1 (id :Text, enabled :Bool) -> (result :Result);
  # An application to start at login: its desktop entry ("org.kde.kate.desktop", as the apps
  # service names it) is copied to the user's directory; already there: turned on. id: the new entry
  addApplication @2 (application :Text) -> (result :Result, id :Text);
  # An entry of the user's own (origin user) is deleted; system entries are turned off instead
  remove @3 (id :Text) -> (result :Result);
}
