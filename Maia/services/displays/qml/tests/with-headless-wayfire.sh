#!/bin/sh
# Runs a Qt test on Wayland, in Wayfire headless with one output (pixman, no input) and its IPC
# (plugins ipc, ipc-rules: outputs plugged in and out with wayfire/create-headless-output and
# wayfire/destroy-headless-output). Nothing of a running session: its own runtime dir, no MAIA_*
# variable. Exit 77 (skipped) without wayfire.
#
#   with-headless-wayfire.sh <test> [arguments...]
# The test gets WAYLAND_DISPLAY, QT_QPA_PLATFORM=wayland and _WAYFIRE_SOCKET.
set -eu
command -v wayfire >/dev/null 2>&1 || { echo "no wayfire: skipped"; exit 77; }
dir=$(mktemp -d /tmp/mdw-XXXXXX)
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -rf "$dir"' EXIT INT TERM
mkdir -m 700 "$dir/run"
printf '[core]\nplugins = ipc ipc-rules\nxwayland = false\n' > "$dir/wayfire.ini"

env -i PATH=/usr/bin:/bin HOME="$dir" XDG_RUNTIME_DIR="$dir/run" _WAYFIRE_SOCKET="$dir/ipc" \
    WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    wayfire -c "$dir/wayfire.ini" > "$dir/wayfire.log" 2>&1 &
pid=$!
i=0
until [ -S "$dir/ipc" ] && ls "$dir/run" | grep -q '^wayland-[0-9]*$'; do
    i=$((i + 1))
    [ $i -lt 200 ] || { echo "wayfire did not start" >&2; cat "$dir/wayfire.log" >&2; exit 1; }
    sleep 0.05
done
display=$(ls "$dir/run" | grep '^wayland-[0-9]*$' | head -1)
# Not exec: the trap ends Wayfire afterwards
env -i PATH=/usr/bin:/bin HOME="$dir" XDG_RUNTIME_DIR="$dir/run" WAYLAND_DISPLAY="$display" \
    QT_QPA_PLATFORM=wayland _WAYFIRE_SOCKET="$dir/ipc" LANG=C.UTF-8 "$@"
