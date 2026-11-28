@0xa2f466dc37484b3d;

# Contract of the Maia files service (maia.files, version 1).
#
# The service (service/, Rust, maia-files-service) is the only part of a Maia session that reads
# and changes the user's files for the shells and Maia's apps: the content of folders and its
# changes, search, places and drives, recent files, the trash, and the operations (new folder,
# rename, copy, move, to the trash) as jobs with progress. A file manager only draws.
#
# Socket: $XDG_RUNTIME_DIR/maia/files-$WAYLAND_DISPLAY.sock (FileService).
# QML: Maia.Files (qml/).
#
# Rules:
# - Paths are absolute ("/home/anna/Documents"); names are names in a folder, never paths.
# - Lists come in batches to a listener the client passes: the first batch is small (100 entries),
#   so a folder shows in the first frame also when it holds tens of thousands of files, the next
#   ones larger. Then the changes, live (inotify), gathered for a moment: copying 500 files into a
#   folder is a few messages, not 500.
# - A subscription (watching, searching, a job) lasts while the client keeps its handle: dropping
#   the handle ends it in the service, also when the client crashes.
# - Only data: types are MIME types with the system's names for them (shared-mime-info, in the
#   session's language), icons are names of the icon theme with a generic one to fall back on; how
#   a file looks is the shell's.
# - Nothing waits for the disk in the service's event loop: reading folders, copying and the trash
#   run on blocking threads. A slow disk delays only its own request.
# - Deleting always goes to the trash; there is no permanent deletion except emptying the trash.

using Cxx = import "/capnp/c++.capnp";
$Cxx.namespace("MaiaFiles::Contract");

# ---------------------------------------------------------------------------------------------
# Values
# ---------------------------------------------------------------------------------------------

struct Entry {
  name @0 :Text;
  isDir @1 :Bool;           # a folder, or a link to one
  isSymlink @2 :Bool;
  isHidden @3 :Bool;        # starts with "."
  size @4 :UInt64;          # bytes; 0 for folders
  modified @5 :Int64;       # ms since 1970
  mimeType @6 :Text;        # "application/pdf", "inode/directory"
  typeName @7 :Text;        # the system's name of the type, in the session's language ("PDF document")
  iconName @8 :Text;        # an icon of the theme ("application-pdf", "folder-documents")
  genericIconName @9 :Text; # the icon to fall back on when the theme lacks iconName ("x-office-document")
  location @10 :Text;       # the folder it lies in (search results and recent files come from many)
  canWrite @11 :Bool;       # the user may rename it, move it or put it in the trash
  isExecutable @12 :Bool;   # a program or a script with the executable bit
  symlinkTarget @13 :Text;  # where a link points, "" none
}

# A standard place: the home folder or an XDG folder, as the system has them (user-dirs.dirs).
# The user can only hide one from the sidebars, not remove or rename it.
struct Place {
  name @0 :Text;            # the folder's name ("Documents", in the user's own language)
  path @1 :Text;
  iconName @2 :Text;
  kind @3 :PlaceKind;
  hidden @4 :Bool;          # hidden from the sidebars by the user
}

# One of the user's bookmarks (pinned folders): any folder they chose, in their order.
# Kept in KDE's file of places ($XDG_DATA_HOME/user-places.xbel), so Dolphin and KDE's file
# dialogs show the same ones.
struct Bookmark {
  id @0 :Text;              # for the changes below
  name @1 :Text;            # the user's name for it (the folder's name at first)
  uri @2 :Text;             # "file:///home/anna/Projekty", or another scheme
  path @3 :Text;            # the local path; "" for other schemes
  iconName @4 :Text;
}

enum PlaceKind {
  home @0;
  desktop @1;
  documents @2;
  downloads @3;
  music @4;
  pictures @5;
  videos @6;
  templates @7;
  publicShare @8;
}

struct Drive {
  name @0 :Text;            # its label, or the name of its mount point
  mountPoint @1 :Text;
  device @2 :Text;
  fsType @3 :Text;
  total @4 :UInt64;         # bytes
  free @5 :UInt64;          # bytes the user can write
  removable @6 :Bool;       # mounted under /media or /run/media (a USB stick)
  isRoot @7 :Bool;          # the system's own
}

struct TrashedEntry {
  entry @0 :Entry;          # as it is in the trash; entry.location is where it came from
  id @1 :Text;              # for restore() and purge()
  originalPath @2 :Text;
  deleted @3 :Int64;        # ms since 1970
}

struct Result {
  ok @0 :Bool;
  message @1 :Text;         # what went wrong, for people ("“a.txt” already exists in this folder")
}

# ---------------------------------------------------------------------------------------------
# Listeners and handles
# ---------------------------------------------------------------------------------------------

interface DirectoryListener {
  batch @0 (entries :List(Entry));          # part of the first list
  snapshotDone @1 (count :UInt32);          # the first list is complete
  added @2 (entries :List(Entry));          # live changes
  removed @3 (names :List(Text));
  changed @4 (entries :List(Entry));
  failed @5 (message :Text);                # no such folder, no permission, the folder went away
}

interface PlacesListener {
  # The standard places and the bookmarks, whole, at the start and after every change (also one
  # made by Dolphin or another program)
  changed @0 (places :List(Place), bookmarks :List(Bookmark));
}

interface TrashListener {
  snapshot @0 (entries :List(TrashedEntry));
  changes @1 (added :List(TrashedEntry), removed :List(Text));   # removed: ids
}

interface Subscription {
  cancel @0 ();                             # the same as dropping it
}

enum ConflictChoice {
  replace @0;               # the existing one goes (a folder: merged, its files replaced)
  skip @1;
  keepBoth @2;              # the new one gets a free name ("photo (2).jpg")
  cancel @3;                # the whole job stops
}

enum ConflictPolicy {
  ask @0;                   # JobListener.conflict() decides each one
  replace @1;
  skip @2;
  keepBoth @3;
}

interface JobListener {
  progress @0 (doneBytes :UInt64, totalBytes :UInt64, doneItems :UInt32, totalItems :UInt32, current :Text);
  # A name that exists already where an item goes (policy ask). forAll: the same for the rest.
  conflict @1 (source :Entry, existing :Entry) -> (choice :ConflictChoice, forAll :Bool);
  finished @2 (result :Result, created :List(Text));   # created: the new items' paths (to select them)
}

enum TransferMode {
  copy @0;
  move @1;
}

# ---------------------------------------------------------------------------------------------
# The service
# ---------------------------------------------------------------------------------------------

interface FileService {
  info @0 () -> (homePath :Text, serviceVersion :Text);
  places @1 () -> (places :List(Place));                # home and the XDG folders that exist (see watchPlaces)
  drives @2 () -> (drives :List(Drive));                # mounted file systems of disks
  recent @3 (limit :UInt32) -> (entries :List(Entry));  # recently used files that still exist, newest first
  stat @4 (path :Text) -> (entry :Entry, result :Result);

  # A folder: its entries in batches, then its changes while the client keeps the subscription
  watchDirectory @5 (path :Text, listener :DirectoryListener) -> (subscription :Subscription);
  # By name in a folder and the folders below it; results in batches, the end is snapshotDone
  search @6 (path :Text, query :Text, listener :DirectoryListener) -> (subscription :Subscription);

  createFolder @7 (parent :Text, baseName :Text) -> (name :Text, result :Result);   # a free name
  rename @8 (parent :Text, oldName :Text, newName :Text) -> (result :Result);

  # Jobs: progress and the end come to the listener; dropping the job cancels it
  transfer @9 (sources :List(Text), destination :Text, mode :TransferMode, conflicts :ConflictPolicy,
               listener :JobListener) -> (job :Subscription);
  trash @10 (paths :List(Text), listener :JobListener) -> (job :Subscription);

  # The trash (the freedesktop.org specification: every trash of the user's drives)
  watchTrash @11 (listener :TrashListener) -> (subscription :Subscription);
  restore @12 (ids :List(Text), listener :JobListener) -> (job :Subscription);
  emptyTrash @13 (listener :JobListener) -> (job :Subscription);
  purge @14 (ids :List(Text), listener :JobListener) -> (job :Subscription);   # gone for good

  # The sidebars: the standard places and the user's bookmarks, followed live
  watchPlaces @15 (listener :PlacesListener) -> (subscription :Subscription);
  # A folder as a bookmark, before the bookmark `before` ("" at the end); name "" the folder's.
  # A standard place is not added but shown again when it was hidden.
  addBookmark @16 (path :Text, name :Text, before :Text) -> (result :Result);
  removeBookmark @17 (id :Text) -> (result :Result);
  renameBookmark @18 (id :Text, name :Text) -> (result :Result);
  moveBookmark @19 (id :Text, before :Text) -> (result :Result);      # before "": to the end
  setPlaceHidden @20 (path :Text, hidden :Bool) -> (result :Result);
}
