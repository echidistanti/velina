#!/usr/bin/env bash
# Opens the AppImage on a virtual screen and fails if its window stays empty.
# opens.sh <AppImage> <folder for the picture and the log>
set -euo pipefail
mkdir -p "$2"; chmod +x "$1"
export VELINA_HOME=/tmp/velina-home APPIMAGE_EXTRACT_AND_RUN=1 XDG_CURRENT_DESKTOP=XFCE LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=info
# The window has a transparent edge: without a compositor nothing of it is seen.
dbus-launch xfwm4 --compositor=on --vblank=off > /dev/null 2>&1 &
sleep 3
"$(realpath "$1")" "$PWD/tests/data/sample.pdf" > "$2/log.txt" 2>&1 & pid=$!
sleep 20
import -window root "$2/window.png"
cat "$2/log.txt"
kill -0 $pid
xdotool search --onlyvisible --class velina
colours=$(identify -format %k "$2/window.png"); echo "$colours colours"
test "$colours" -gt 40
