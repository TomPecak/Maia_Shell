#!/bin/sh
# Runs a command next to the real audio service, which talks through libpulse to a fake PulseAudio
# server (a laptop: speakers, a monitor's HDMI sound, a microphone, Firefox playing; no sound at
# all), its settings in a file of its own. Nothing of a running session: no MAIA_* variable, its own
# home (libpulse's cookie), the service's own sockets.
#
#   with-audio-service.sh <maia-fake-pulse-server> <maia-audio-service> <command...>
# The command gets MAIA_AUDIO_SOCKET.
set -eu
fake=$1
service=$2
shift 2
runtime="${XDG_RUNTIME_DIR:-/tmp}"
dir=$(mktemp -d "$runtime/mas-XXXXXX")
socket="$dir/a.sock"
trap 'kill "$pid" "$fake_pid" 2>/dev/null || true; rm -rf "$dir"' EXIT INT TERM

"$fake" "$dir/pulse.sock" 2> "$dir/fake.log" &
fake_pid=$!
env -i PATH=/usr/bin:/bin HOME="$dir" XDG_RUNTIME_DIR="$runtime" LANG=C.UTF-8 \
    PULSE_SERVER="unix:$dir/pulse.sock" MAIA_AUDIO_SOCKET="$socket" MAIA_AUDIO_SETTINGS="$dir/maia-audio-service.json" \
    "$service" 2> "$dir/service.log" &
pid=$!
i=0
while [ ! -S "$socket" ]; do
    i=$((i + 1))
    [ $i -lt 100 ] || { echo "maia-audio-service did not start" >&2; cat "$dir/service.log" >&2; exit 1; }
    sleep 0.05
done
# Not exec: the trap ends the service and the fake server afterwards
env MAIA_AUDIO_SOCKET="$socket" "$@"
