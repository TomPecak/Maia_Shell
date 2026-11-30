#!/bin/sh
# Runs a command next to the real apps service, in a home of its own: three terminals (Foot,
# Konsole, QTerminal: Foot first by name) and KDE's choice of QTerminal in kdeglobals. Nothing of
# a running session: no MAIA_* variable, the service's own socket.
#
#   with-apps-service.sh <maia-apps-service> <command...>
# The command gets MAIA_APPS_SOCKET, and TEST_ROOT (the home of the test: config/kdeglobals).
set -eu
service=$1
shift
root=$(mktemp -d)
socket="${XDG_RUNTIME_DIR:-/tmp}/mst-$$.sock"
trap 'kill "$pid" 2>/dev/null || true; rm -rf "$root" "$socket"' EXIT INT TERM

mkdir -p "$root/data/applications" "$root/config" "$root/bin"
for name in foot konsole qterminal; do
    printf '#!/bin/sh\n' > "$root/bin/$name"
    chmod +x "$root/bin/$name"
done
# id, name (not with "set --": that would take the command's arguments)
terminal() {
    printf '[Desktop Entry]\nType=Application\nName=%s\nExec=%s\nCategories=System;TerminalEmulator;\n' \
        "$2" "$root/bin/${1##*.}" > "$root/data/applications/$1.desktop"
}
terminal foot Foot
terminal org.kde.konsole Konsole
terminal qterminal QTerminal
printf '[General]\nTerminalApplication=qterminal\nTerminalService=qterminal.desktop\n' > "$root/config/kdeglobals"

env -i PATH=/usr/bin:/bin HOME="$root" XDG_DATA_HOME="$root/data" XDG_DATA_DIRS="$root/system" \
    XDG_CONFIG_HOME="$root/config" XDG_CONFIG_DIRS="$root/system-config" LANG=C.UTF-8 \
    MAIA_APPS_SOCKET="$socket" "$service" &
pid=$!
i=0
while [ ! -S "$socket" ]; do
    i=$((i + 1))
    [ $i -lt 100 ] || { echo "maia-apps-service did not start" >&2; exit 1; }
    sleep 0.05
done
# Not exec: the trap ends the service afterwards
env MAIA_APPS_SOCKET="$socket" TEST_ROOT="$root" "$@"
