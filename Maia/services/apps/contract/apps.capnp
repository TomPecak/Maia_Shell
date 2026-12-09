@0xc93be0d7a3f1e2b4;

# Contract of the Maia apps service (maia.apps, version 1).
#
# The service (service/, Rust, maia-apps-service) knows the applications of the session and what
# opens what: the desktop entries (.desktop files of $XDG_DATA_HOME and $XDG_DATA_DIRS, followed
# while the session runs), the default applications and the associations (mimeapps.list, with the
# parents of a type: a text/x-csrc opens with what opens text/plain), and it starts applications,
# with files or URLs and the activation token of the click that asked for it.
#
# Socket: $XDG_RUNTIME_DIR/maia/apps-$WAYLAND_DISPLAY.sock (AppService).
# QML: Maia.Apps (qml/).
#
# Rules:
# - An application is its desktop entry id ("org.kde.kate.desktop").
# - Files are absolute paths or URLs ("/home/anna/a.txt", "file:///home/anna/a.txt",
#   "https://…"); a type is a MIME type ("text/plain", "inode/directory", "x-scheme-handler/https").
# - Only data: names and icons as the desktop entries give them (in the session's language).
# - Starting an application never waits for it: launch() answers when the program is started.

using Cxx = import "/capnp/c++.capnp";
$Cxx.namespace("MaiaApps::Contract");

struct App {
  id @0 :Text;              # the desktop entry id ("org.kde.kate.desktop")
  name @1 :Text;            # Name=, localized
  genericName @2 :Text;     # GenericName= ("Text Editor")
  comment @3 :Text;         # Comment=
  icon @4 :Text;            # Icon=: an icon of the theme, or an absolute path
  categories @5 :List(Text);
  keywords @6 :List(Text);
  mimeTypes @7 :List(Text); # what it says it opens (MimeType=)
  terminal @8 :Bool;        # runs in a terminal
  noDisplay @9 :Bool;       # not for menus (it may still open files)
  takesFiles @10 :Bool;     # Exec= has a place for files or URLs (%f %F %u %U)
}

struct Result {
  ok @0 :Bool;
  message @1 :Text;         # what went wrong, for people
}

interface AppsListener {
  # Every application again (after a change of the desktop entries: a few per installation)
  apps @0 (apps :List(App));
}

interface FavoritesListener {
  # The favourites again, whole, in the user's order (after every change)
  favorites @0 (apps :List(Text));
}

interface PinsListener {
  # The pinned applications of one list again, whole, in the user's order (after every change)
  pins @0 (apps :List(Text));
}

# Pinned applications: lists of desktop entry ids that a shell shows on a taskbar, a dock or a
# start menu, in the user's order. A list is named by its scope and a panel name the shell
# chooses ("taskbar", "dock", "startMenu"); shells that use the same name in the same scope share
# the list on purpose.
enum PinScope {
  global @0;      # a panel of every frontend
  frontend @1;    # a panel of one frontend (its own, whatever the panel's name)
}

struct PinList {
  scope @0 :PinScope;
  # scope frontend: the frontend's stable id ("org.maia.lumen"). For now every frontend names
  # itself here; once a shell process knows its frontend (TODO.md, item 9) an empty one will mean
  # the caller's, and only an editor of other frontends' lists (Maia Settings) will name one.
  frontend @1 :Text;
  # The panel's name: letters, digits, ".", "_" and "-"
  panel @2 :Text;
}

interface Subscription {
  cancel @0 ();             # the same as dropping it
}

interface AppService {
  # All applications, then all again after every change, while the client keeps the subscription
  watchApps @0 (listener :AppsListener) -> (subscription :Subscription);

  # What opens a type: its default (or "" none) and every application that can open it, the
  # default first, then the ones the type and its parents are associated with
  appsFor @1 (mimeType :Text) -> (defaultApp :Text, apps :List(App));

  # The default for a type, in the user's mimeapps.list; "" removes the user's choice
  setDefault @2 (mimeType :Text, app :Text) -> (result :Result);

  # Starts an application with these files or URLs (none: just the application); in
  # workingDirectory when it is not "" (a terminal in a folder)
  launch @3 (app :Text, uris :List(Text), activationToken :Text, workingDirectory :Text) -> (result :Result);

  # Opens each file or URL with the default of its type (the files' types are read here)
  open @4 (uris :List(Text), activationToken :Text) -> (result :Result);

  # The terminals installed (TerminalEmulator), and the user's default: the one of KDE's
  # kdeglobals ([General] TerminalService), else $TERMINAL, else Konsole, GNOME's, the first one.
  # The same terminal runs the Terminal=true applications.
  terminals @5 () -> (terminals :List(App), defaultTerminal :Text);
  # The user's choice, in kdeglobals: KDE's programs (Dolphin) open the same one
  setDefaultTerminal @6 (app :Text) -> (result :Result);
  # The default terminal in a folder (its own option for it, and the folder as working directory)
  openTerminal @7 (folder :Text, activationToken :Text) -> (result :Result);

  # The user's favourite applications: one list of desktop entry ids for every shell, in the
  # user's order, kept by the service (~/.config/maia/<version>/maia-apps-service.json). An id of an
  # application that is not installed (any more) stays in the list. Not what a shell pins to its
  # own taskbar or dock: that is the shell's own layout.
  # At once, then after every change, while the client keeps the subscription
  watchFavorites @8 (listener :FavoritesListener) -> (subscription :Subscription);
  # Before the favourite `before` ("" or not a favourite: at the end); already one: it moves there
  addFavorite @9 (app :Text, before :Text) -> (result :Result);
  removeFavorite @10 (app :Text) -> (result :Result);

  # The pinned applications of a list: at once, then after every change, while the client keeps
  # the subscription. Kept by the service with its other settings (maia-apps-service.json). An id of an application that is not installed (any more) stays in the list.
  # A list never saved starts as `defaults`: from each group of alternatives ("firefox.desktop",
  # "firefox_firefox.desktop") the first one installed; the list is saved then, so a later change
  # of a shell's defaults leaves the user's list alone.
  watchPins @11 (list :PinList, defaults :List(List(Text)), listener :PinsListener) -> (subscription :Subscription);
  # Before the pinned `before` ("" or not pinned: at the end); already pinned: it moves there
  pin @12 (list :PinList, app :Text, before :Text) -> (result :Result);
  unpin @13 (list :PinList, app :Text) -> (result :Result);
}
