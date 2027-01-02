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
xdotool mousemove 137 294 mousedown 1; sleep 0.5; xdotool mousemove 300 354; sleep 0.5; xdotool mousemove 480 418 mouseup 1; sleep 2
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
xdotool mousemove 75 144 click 1; sleep 5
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
# The menu, the light of the night with something found, going back, the scroll bar dragged half way, a narrow window.
wait $pid || true
"$app" "$PWD/tests/data/sample.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key ctrl+5; xdotool key ctrl+5; sleep 1; xdotool key ctrl+f; xdotool type --delay 60 "line 7"; sleep 4
import -window root "$out/25-night.png"
xdotool key Escape; xdotool key ctrl+5; xdotool mousemove 120 37 click 1; sleep 3
import -window root "$out/26-menu.png"
xdotool key Escape; sleep 1; xdotool mousemove 912 200 mousedown 1; sleep 0.5; xdotool mousemove 912 560; sleep 2
import -window root "$out/27-scroll-bar.png"
xdotool mouseup 1; sleep 1; xdotool key alt+Left; sleep 2
import -window root "$out/28-went-back.png"
xdotool key Tab; xdotool key Tab; xdotool key Tab; sleep 1; xdotool key F9; sleep 1
xdotool windowsize "$(xdotool search --onlyvisible --class velina | head -1)" 560 800; sleep 3
import -window root "$out/29-narrow.png"
xdotool key F9; sleep 1; xdotool key ctrl+q; wait $pid || true; sleep 1
"$app" >> "$out/log.txt" 2>&1 & pid=$!; sleep 8
import -window root "$out/30-empty.png"
xdotool key ctrl+comma; sleep 2
import -window root "$out/30b-settings.png"
xdotool key Escape; sleep 1

# Closed with the button right after moving, the place is kept. One page at a time again: two are short enough for the last to stay under the first.
xdotool key ctrl+q; wait $pid || true
"$app" "$PWD/tests/data/sample.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key ctrl+3; sleep 1; xdotool key Home; sleep 2; xdotool key End; sleep 0.2; xdotool mousemove 896 39 click 1
wait $pid || true
closed="$(python3 -c "import json; print([e['place']['page'] for f, e in json.load(open('$VELINA_HOME/places.json')).items() if f.endswith('sample.pdf')])")"; echo "closed on $closed"

# A comic with broken pages: they are lost, the others are there.
bad=$(mktemp -d)
convert -size 800x1200 plasma:orange-teal "$bad/1.jpg"; cp "$bad/1.jpg" "$bad/4.jpg"
head -c 9000 "$bad/1.jpg" > "$bad/2.jpg"; head -c 20000 /dev/urandom > "$bad/3.png"
(cd "$bad" && zip -q bad.cbz ./*.jpg ./*.png)
"$app" "$bad/bad.cbz" >> "$out/log.txt" 2>&1 & pid=$!; sleep 8
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key ctrl+2; sleep 1; xdotool key F9; sleep 4
import -window root "$out/31-broken-pages.png"
kill -0 $pid

# A form: filled with the keyboard from the first field on, saved, and read by another program. There are no file dialogs
# here, so the copy goes next to the original. Then a date that is none, and the question before closing.
xdotool key ctrl+q; wait $pid || true
forms=$(mktemp -d); cp tests/data/form.pdf "$forms/form.pdf"
"$app" "$forms/form.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
import -window root "$out/32-form.png"
typed() { xdotool type --delay 40 "$1"; sleep 0.3; xdotool key Tab; sleep 0.3; }
xdotool mousemove 373 282 click 1; sleep 1
typed "Mario Rossi"; typed "abcde"; typed "31/12/2026"; typed "10.5"; typed "2"
xdotool key space; sleep 0.5; xdotool key Tab; sleep 0.3; xdotool key Tab; sleep 0.3; xdotool key space; sleep 0.5
xdotool key Tab; sleep 0.3; xdotool key Tab; sleep 0.3; xdotool key space; sleep 1
import -window root "$out/33-choices.png"
xdotool key Down; xdotool key Down; xdotool key Down; sleep 0.3; xdotool key Return; sleep 0.5; xdotool key Tab; sleep 0.5
xdotool type --delay 40 "one"; xdotool key Return; typed "two"; xdotool type --delay 40 "Napoli"; sleep 1
import -window root "$out/34-second-page.png"
xdotool key ctrl+shift+s; sleep 4; xdotool key Escape; xdotool key Home; sleep 3
import -window root "$out/35-filled.png"
filled="$(python3 .github/fields.py "$forms/form filled.pdf" || true)"; echo "$filled"
cmp tests/data/form.pdf "$forms/form.pdf"
xdotool mousemove 330 368 click 1; sleep 1; xdotool key ctrl+a; xdotool type --delay 40 "soon"; xdotool key Return; sleep 1
import -window root "$out/36-refused.png"
xdotool mousemove 896 39 click 1; sleep 2
import -window root "$out/37-question.png"
xdotool key Escape; sleep 1; kill -0 $pid; xdotool key ctrl+q; sleep 1; xdotool key shift+Tab; xdotool key Return; sleep 2
if kill -0 $pid 2> /dev/null; then echo "still open"; fi

# Turned to the right: the text found and selected is where it is seen, and the copy saved is turned too.
kill $pid 2> /dev/null || true; wait $pid || true
cp tests/data/sample.pdf "$forms/turned.pdf"
"$app" "$forms/turned.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key ctrl+r; sleep 1; xdotool key ctrl+f; xdotool type --delay 60 "line 7"; sleep 3
import -window root "$out/38-turned.png"
xdotool key Escape; xdotool key ctrl+shift+s; sleep 4; xdotool key ctrl+q; wait $pid || true
rotated="$(python3 -c "import sys, pypdf; print([p.rotation for p in pypdf.PdfReader(sys.argv[1]).pages])" "$forms/turned rotated.pdf" || true)"; echo "$rotated"

# Notes: marked, commented, drawn, written in the file itself, and read by a program that is not Velina.
cp tests/data/sample.pdf "$forms/noted.pdf"
"$app" "$forms/noted.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool mousemove 137 294 mousedown 1; sleep 0.5; xdotool mousemove 300 294; sleep 0.5; xdotool mousemove 480 294 mouseup 1; sleep 2
xdotool click 3; sleep 1
import -window root "$out/41-menu.png"
xdotool key Escape; sleep 1
xdotool key h; sleep 2; xdotool mousemove 200 294 click 1; sleep 1; xdotool type --delay 60 "mine"; sleep 1
import -window root "$out/42-note.png"
xdotool key Escape; sleep 1; xdotool key d; sleep 1
xdotool mousemove 200 714 mousedown 1; sleep 0.3; xdotool mousemove 300 734; sleep 0.3; xdotool mousemove 400 754 mouseup 1; sleep 3
xdotool key Escape; sleep 1; xdotool key ctrl+s; sleep 3
import -window root "$out/43-saved.png"
xdotool key ctrl+q; wait $pid || true
cmp -n "$(stat -c %s tests/data/sample.pdf)" tests/data/sample.pdf "$forms/noted.pdf"
noted="$(python3 -c "import sys, pypdf; print([(a.get_object()['/Subtype'], a.get_object().get('/Contents')) for p in pypdf.PdfReader(sys.argv[1]).pages for a in p.get('/Annots') or [] if a.get_object()['/Subtype'] != '/Popup'])" "$forms/noted.pdf" || true)"; echo "$noted"

# Printing, with a CUPS that is only a few lines and keeps what it is given.
cups=$(mktemp -d)
cat > "$cups/lpstat" <<'SH'
#!/bin/sh
case "$*" in *-e*) printf 'Home\nHP_Envy\n';; *) printf 'printer Home is idle.\n\tDescription: Home printer\nsystem default destination: Home\n';; esac
SH
cat > "$cups/lpoptions" <<'SH'
#!/bin/sh
printf 'PageSize/Media Size: Letter *A4 A5\nDuplex/2-Sided Printing: *None DuplexNoTumble DuplexTumble\n'
SH
cat > "$cups/lp" <<'SH'
#!/bin/sh
here="$(dirname "$0")"; echo "$*" > "$here/words"; cat > "$here/printed.pdf"; echo "request id is Home-1 (0 file(s))"
SH
chmod +x "$cups"/*
PATH="$cups:$PATH" "$app" "$forms/noted.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key ctrl+p; sleep 5
import -window root "$out/44-print.png"
xdotool key Return; sleep 4
import -window root "$out/45-printed.png"
xdotool key ctrl+q; wait $pid || true
told="$(cat "$cups/words" || true)"; echo "$told"
printed="$(python3 -c "import sys, pypdf; print([[round(float(v)) for v in p.mediabox[2:]] for p in pypdf.PdfReader(sys.argv[1]).pages])" "$cups/printed.pdf" || true)"; echo "$printed"

# A link to a note half way down the last page, and back.
"$app" "$PWD/tests/data/links.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool mousemove 200 324; sleep 2
import -window root "$out/39-link-address.png"
xdotool mousemove 200 264 click 1; sleep 2
import -window root "$out/40-link-followed.png"
xdotool key ctrl+q; wait $pid || true
followed="$(python3 -c "import json; print([e['place']['page'] for f, e in json.load(open('$VELINA_HOME/places.json')).items() if f.endswith('links.pdf')])")"; echo "link to $followed"

# Comics: a big CBZ, that has to open at once, and a solid CBR made by the real RAR. Page 5 is a double one.
comic=$(mktemp -d); mkdir "$comic/pages"
for n in $(seq 1 12); do
  size=1400x2100; if [ "$n" = 5 ]; then size=2800x2100; fi
  convert -size $size plasma:orange-teal -quality 92 -gravity center -pointsize 500 -fill white -annotate 0 "$n" "$comic/pages/page$n.jpg"
done
convert -size 2000x3000 xc:gray +noise Random -quality 98 "$comic/noise.jpg"
(cd "$comic" && rar a -s -m5 -inul solid.cbr pages && cp -r pages big && for n in $(seq 100 249); do ln noise.jpg "big/page$n.jpg"; done && zip -q -0 -r big.cbz big)
ls -l "$comic"/*.cb?
comic() { "$app" "$1" >> "$out/log.txt" 2>&1 & pid=$!; sleep "$2"; xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true; }
comic "$comic/big.cbz" 10
big=$(ps -eo pid,args --sort=-rss | grep -m1 "[b]ig.cbz" | awk '{print $1}')
grep -E "^(VmHWM|VmRSS)" "/proc/$big/status" || true
grep -E "^rchar" "/proc/$big/io" || true
import -window root "$out/20-cbz.png"
xdotool key ctrl+2; sleep 1; xdotool key ctrl+3; sleep 1; xdotool key F9; sleep 1
for n in 1 2 3; do xdotool key Next; sleep 0.5; done; sleep 5
import -window root "$out/21-cbz-two.png"
xdotool key End; sleep 5
grep -E "^(VmHWM|VmRSS)" "/proc/$big/status" || true
import -window root "$out/22-cbz-end.png"
xdotool key ctrl+q; wait $pid || true
comic "$comic/solid.cbr" 10
import -window root "$out/23-cbr.png"
ls -d /tmp/velina-*/ || true
xdotool key ctrl+3; sleep 1; xdotool key F11; sleep 3; xdotool key F11; sleep 3; xdotool key Right; sleep 1; xdotool key Right; sleep 4
import -window root "$out/24-cbr-alone.png"
xdotool key Escape; sleep 3; xdotool key ctrl+q; wait $pid || true; sleep 1
echo "left behind: $(ls -d /tmp/velina-*/ 2> /dev/null | grep -v velina-home || true)"

# Two books and a PDF in a window: a tab each, a bookmark in the second chapter, one tab closed with its key, and a colour.
cp tests/data/book.epub "$forms/other.epub"
echo '{"accent":"Violet","mode":"Light"}' > "$VELINA_HOME/settings.json"
"$app" "$PWD/tests/data/book.epub" "$PWD/tests/data/sample.pdf" "$forms/other.epub" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key End; sleep 2; xdotool key ctrl+d; sleep 1; xdotool key F9; sleep 3
import -window root "$out/46-book.png"
xdotool key ctrl+Tab; sleep 4; xdotool key ctrl+w; sleep 4
import -window root "$out/47-tabs.png"
xdotool key ctrl+q; wait $pid || true
marked="$(python3 -c "import json; print([m['name'] for f, e in json.load(open('$VELINA_HOME/places.json')).items() if f.endswith('book.epub') for m in e.get('marks', [])])")"; echo "$marked"
opened="$(python3 -c "import json; print(sorted(f.rsplit('/')[-1] for f in json.load(open('$VELINA_HOME/places.json')) if f.endswith('.epub')))")"; echo "$opened"

# With no printer, the panel saves a flat file; with no file dialog, next to the one it comes from.
printf '#!/bin/sh\nexit 0\n' > "$cups/lpstat"
PATH="$cups:$PATH" "$app" "$forms/noted.pdf" >> "$out/log.txt" 2>&1 & pid=$!; sleep 10
xdotool windowactivate --sync "$(xdotool search --onlyvisible --class velina | head -1)" || true
xdotool key ctrl+p; sleep 5
import -window root "$out/46-save-pdf.png"
xdotool key Return; sleep 5
import -window root "$out/47-saved-pdf.png"
xdotool key ctrl+q; wait $pid || true
flat="$(python3 -c "import sys, pypdf; r = pypdf.PdfReader(sys.argv[1]); print(len(r.pages), sum(len(p.get('/Annots') or []) for p in r.pages))" "$forms/noted (flat).pdf" || true)"; echo "$flat"


# Last, so that the pictures are all there to look at.
test "$marked" = "['Second chapter']"
test "$opened" = "['book.epub', 'other.epub']"
grep -q "line 3" <<< "$copied"
grep -q "'/Highlight', 'mine'" <<< "$noted"; grep -q "'/Ink'" <<< "$noted"
test "$told" = "-d Home -n 1 -t noted.pdf -o media=A4 -o sides=one-sided -o collate=true -o print-scaling=none -o fit-to-page=false"
test "$printed" = "[[595, 842], [595, 842], [595, 842]]"
test "$flat" = "3 0"
test "$closed" = "[2]"
test "$followed" = "[2]"
test "$rotated" = "[90, 90, 90]"
grep -qx "name=Mario Rossi code=abcde date=31/12/2026 total=12.5 agree=/Yes colour=/green city=Torino notes=one two place=Napoli" <<< "$filled"
