#!/usr/bin/env bash
# Opens the AppImage on a virtual screen and fails if its window stays empty.
# opens.sh <AppImage> <folder for the picture and the log>
set -euo pipefail
mkdir -p "$2"; chmod +x "$1"
export VELINA_HOME=/tmp/velina-home
export APPIMAGE_EXTRACT_AND_RUN=1 XDG_CURRENT_DESKTOP=XFCE LIBGL_ALWAYS_SOFTWARE=1 RUST_LOG=info
rm -rf "$VELINA_HOME"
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

# Finding, selecting, copying.
app="$(realpath "$1")"; out="$2"
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key ctrl+f; sleep 1; xdotool type --delay 80 "line 7"; sleep 4
import -window root "$out/7-found.png"
xdotool key Return; sleep 3
import -window root "$out/8-next.png"
xdotool key Escape; sleep 1; xdotool key Home; sleep 3
xdotool mousemove 137 240 mousedown 1; sleep 0.5; xdotool mousemove 300 300; sleep 0.5; xdotool mousemove 480 364 mouseup 1; sleep 2
import -window root "$out/9-selected.png"
xdotool key ctrl+c; sleep 2
copied="$(xclip -selection clipboard -o)"; echo "copied: $copied"
grep -q "line 3" <<< "$copied"

# What a reader does: the password, the zoom, closing, coming back. The pictures are to look at.
xdotool key ctrl+q; wait $pid || true; sleep 2
open_locked() {
  "$app" "$PWD/tests/data/locked.pdf" >> "$out/log.txt" 2>&1 & pid=$!
  sleep 12
  win=$(xdotool search --onlyvisible --class velina | head -1)
  xdotool windowactivate --sync "$win" || true
}
unlock() { xdotool type --delay 80 "velina prova"; xdotool key Return; sleep 6; }
open_locked
import -window root "$out/1-locked.png"
xdotool type --delay 80 "wrong"; xdotool key Return; sleep 4
import -window root "$out/2-wrong.png"
unlock
import -window root "$out/3-unlocked.png"
xdotool key ctrl+equal; sleep 1; xdotool key ctrl+equal; sleep 4
import -window root "$out/4-zoomed.png"
xdotool key End; sleep 4
import -window root "$out/5-end.png"
xdotool key ctrl+q; sleep 4
cat "$VELINA_HOME/places.json"
grep -q '"page":2' "$VELINA_HOME/places.json"
! grep -q "velina prova" "$VELINA_HOME/places.json"
open_locked; unlock
import -window root "$out/6-again.png"
xdotool key ctrl+q
