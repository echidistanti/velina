#!/usr/bin/env bash
# Unpacks the app as people do, opens a PDF with it as the Finder does, and fails if it is not read. What it says, and
# pictures of the screen, go in opened/.
set -euo pipefail
mkdir -p opened
work="$(cd "$(mktemp -d)" && pwd -P)"
services=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
trap 'pkill -f "$work/Velina.app" || true; "$services" -u "$work/Velina.app" || true; rm -rf "$work"' EXIT
ditto -x -k dist/*.zip "$work"
codesign --verify --deep --strict "$work/Velina.app"
cp tests/data/sample.pdf "$work/un caffè.pdf"
open -n -a "$work/Velina.app" --env VELINA_HOME="$work/home" --stderr "$PWD/opened/log.txt" "$work/un caffè.pdf"
sleep 20
screencapture -x opened/1-window.png || true
cat opened/log.txt
pgrep -f "$work/Velina.app" > /dev/null
cat "$work/home/places.json"
grep -q "un caff" "$work/home/places.json"

# The printers have to be understood whatever the language of the system.
echo "printers: $(lpstat -e | wc -l), with a name: $(LC_ALL=C SOFTWARE=Velina LANG=C lpstat -l -p | grep -c '^printer ' || true)"

# The keys of a Mac, where the runner lets a script press them: pictures to look at.
keys() { osascript -e "tell application \"System Events\" to $1" || true; sleep "$2"; }
keys 'keystroke "f" using command down' 1; keys 'keystroke "line 7"' 4; screencapture -x opened/2-found.png || true
keys 'key code 53' 1; keys 'keystroke "s" using {command down, option down}' 3; screencapture -x opened/3-column.png || true
keys 'keystroke "p" using command down' 6; screencapture -x opened/4-print.png || true
keys 'key code 53' 1; keys 'keystroke "f" using {command down, control down}' 5; screencapture -x opened/5-full-screen.png || true
keys 'keystroke "f" using {command down, control down}' 5; keys 'keystroke "f" using {command down, control down}' 5
# The menus, as the system has them.
osascript -e 'tell application "System Events" to tell process "velina" to get name of menu bar items of menu bar 1' || true
osascript -e 'tell application "System Events" to tell process "velina" to click menu bar item 5 of menu bar 1' || true
sleep 1; screencapture -x opened/6-menu.png || true
