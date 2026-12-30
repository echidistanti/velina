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
xdotool mousemove 137 280 mousedown 1; sleep 0.5; xdotool mousemove 300 340; sleep 0.5; xdotool mousemove 480 404 mouseup 1; sleep 2
import -window root "$out/9-selected.png"
xdotool key ctrl+c; sleep 2
copied="$(xclip -selection clipboard -o || true)"; echo "copied: $copied"

# Ctrl and the wheel, then F11 twice: the page alone, turned with the keys, and back with Esc.
xdotool mousemove 470 500 keydown ctrl click 4 sleep 1 click 4 keyup ctrl; sleep 4
import -window root "$out/10-wheel.png"
xdotool key ctrl+1; sleep 2; xdotool key F11; sleep 4
import -window root "$out/11-fullscreen.png"
xdotool key F11; sleep 5
import -window root "$out/12-page-alone.png"
xdotool key Right; sleep 4
import -window root "$out/13-next-page.png"
xdotool key Escape; sleep 5
import -window root "$out/14-back.png"

# The column, first on the bookmarks and then on the small pages; two pages side by side, also full screen.
xdotool key F9; sleep 4
import -window root "$out/15-index.png"
xdotool mousemove 75 118 click 1; sleep 5
import -window root "$out/16-thumbnails.png"
xdotool key ctrl+3; sleep 1; xdotool key End; sleep 5
import -window root "$out/17-two-pages.png"
xdotool key ctrl+4; sleep 1; xdotool key F9; sleep 1; xdotool key Home; sleep 5
import -window root "$out/18-no-cover.png"
xdotool key F11; sleep 3; xdotool key F11; sleep 5
import -window root "$out/19-two-alone.png"
xdotool key Escape; sleep 4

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
# Last, so that the pictures are all there to look at.
grep -q "line 3" <<< "$copied"
