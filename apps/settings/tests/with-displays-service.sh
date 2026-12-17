#!/bin/sh
# Runs a command next to the real displays service on its fake backend (a 15.6" laptop panel and a
# 27" 4K monitor), its layouts in a file of its own. Nothing of a running session: no MAIA_*
# variable, the service's own socket.
#
#   with-displays-service.sh <maia-displays-service> <command...>
# The command gets MAIA_DISPLAYS_SOCKET.
set -eu
service=$1
shift
runtime="${XDG_RUNTIME_DIR:-/tmp}"
dir=$(mktemp -d "$runtime/mds-XXXXXX")
socket="$dir/d.sock"
trap 'kill "$pid" 2>/dev/null || true; rm -rf "$dir"' EXIT INT TERM

env -i PATH=/usr/bin:/bin HOME="$dir" XDG_RUNTIME_DIR="$runtime" LANG=C.UTF-8 \
    MAIA_DISPLAYS_BACKEND=fake MAIA_DISPLAYS_SOCKET="$socket" MAIA_DISPLAYS_SETTINGS="$dir/maia-displays-service.json" \
    "$service" 2> "$dir/service.log" &
pid=$!
i=0
while [ ! -S "$socket" ]; do
    i=$((i + 1))
    [ $i -lt 100 ] || { echo "maia-displays-service did not start" >&2; cat "$dir/service.log" >&2; exit 1; }
    sleep 0.05
done
# Not exec: the trap ends the service afterwards
env MAIA_DISPLAYS_SOCKET="$socket" "$@"
