#!/bin/sh
# Runs a command next to the real session service (a test session: a fake compositor and shell,
# its autostart only offered, never run), in the home of with-apps-service.sh (TEST_ROOT): the
# same applications, the user's autostart entry "Notes" and the system's "Backup". Nothing of a
# running session: no MAIA_* variable, the service's own sockets.
#
#   with-apps-service.sh <maia-apps-service> with-session-service.sh <maia-session-service> <command...>
# The command gets MAIA_AUTOSTART_SOCKET.
set -eu
service=$1
shift
root=${TEST_ROOT:?with-apps-service.sh first}
dir="$root/session"
runtime="${XDG_RUNTIME_DIR:-/tmp}"
socket="$runtime/mss-$$.sock"
autostart="$runtime/msa-$$.sock"
trap 'kill "$pid" 2>/dev/null || true; rm -f "$socket" "$autostart"' EXIT INT TERM

mkdir -p "$dir" "$root/config/autostart" "$root/system-config/autostart"
printf '#!/bin/sh\ntrap "exit 0" TERM\nWAYLAND_DISPLAY=wayland-test DISPLAY=:42 sh -c "$1"\nwhile :; do sleep 0.05; done\n' > "$dir/compositor.sh"
printf '#!/bin/sh\ntrap "exit 0" TERM\nwhile :; do sleep 0.05; done\n' > "$dir/shell.sh"
cat > "$dir/session.toml" <<TOML
version = 1
[compositor.fake]
command = ["sh", "$dir/compositor.sh"]
ready = "argument"
[[process]]
name = "appMaiaServer"
kind = "shell"
command = ["sh", "$dir/shell.sh"]
TOML
printf '[Desktop Entry]\nType=Application\nName=Notes\nComment=Your notes at hand\nExec=true\n' > "$root/config/autostart/notes.desktop"
printf '[Desktop Entry]\nType=Application\nName=Backup\nComment=Saves your files\nExec=true\n' > "$root/system-config/autostart/org.example.backup.desktop"

env -i PATH=/usr/bin:/bin HOME="$root" XDG_DATA_HOME="$root/data" XDG_DATA_DIRS="$root/system" \
    XDG_CONFIG_HOME="$root/config" XDG_CONFIG_DIRS="$root/system-config" XDG_RUNTIME_DIR="$runtime" \
    XDG_CURRENT_DESKTOP=Maia LANG=C.UTF-8 \
    MAIA_SESSION_MANIFEST="$dir/session.toml" MAIA_SESSION_SOCKET="$socket" MAIA_AUTOSTART_SOCKET="$autostart" \
    MAIA_SESSION_BACKEND=fake MAIA_SESSION_TEST=1 MAIA_VERSION=0.0.test \
    DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent \
    "$service" --compositor fake 2> "$dir/service.log" &
pid=$!
i=0
while [ ! -S "$autostart" ]; do
    i=$((i + 1))
    [ $i -lt 100 ] || { echo "maia-session-service did not start" >&2; cat "$dir/service.log" >&2; exit 1; }
    sleep 0.05
done
# Not exec: the trap ends the service afterwards
env MAIA_AUTOSTART_SOCKET="$autostart" "$@"
