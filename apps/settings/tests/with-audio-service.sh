#!/bin/sh
# Runs a command next to the real audio service on its fake sound server (a laptop: speakers, a
# monitor's HDMI sound, a microphone, Firefox playing), its settings in a file of its own. Nothing
# of a running session: no MAIA_* variable, the service's own sockets, no sound at all.
#
#   with-audio-service.sh <maia-audio-service> <command...>
# The command gets MAIA_AUDIO_SOCKET.
set -eu
service=$1
shift
runtime="${XDG_RUNTIME_DIR:-/tmp}"
dir=$(mktemp -d "$runtime/mas-XXXXXX")
socket="$dir/a.sock"
trap 'kill "$pid" 2>/dev/null || true; rm -rf "$dir"' EXIT INT TERM

env -i PATH=/usr/bin:/bin HOME="$dir" XDG_RUNTIME_DIR="$runtime" LANG=C.UTF-8 \
    MAIA_AUDIO_BACKEND=fake MAIA_AUDIO_SOCKET="$socket" MAIA_AUDIO_SETTINGS="$dir/maia-audio-service.json" \
    "$service" 2> "$dir/service.log" &
pid=$!
i=0
while [ ! -S "$socket" ]; do
    i=$((i + 1))
    [ $i -lt 100 ] || { echo "maia-audio-service did not start" >&2; cat "$dir/service.log" >&2; exit 1; }
    sleep 0.05
done
# Not exec: the trap ends the service afterwards
env MAIA_AUDIO_SOCKET="$socket" "$@"
