#!/usr/bin/env bash
# Unpacks the app as people do, opens a PDF with it as the Finder does, and fails if it is not read. What it says goes in
# opened/. No picture: this runs on a Mac somebody uses, and it would show their screen.
set -euo pipefail
mkdir -p opened
work="$(cd "$(mktemp -d)" && pwd -P)"
services=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
trap 'pkill -f "$work/Velina.app" || true; "$services" -u "$work/Velina.app" || true; rm -rf "$work"' EXIT
ditto -x -k dist/*.zip "$work"
codesign --verify --deep --strict "$work/Velina.app"
cp tests/data/sample.pdf "$work/un caffè.pdf"
open -n -g -a "$work/Velina.app" --env VELINA_HOME="$work/home" --stderr "$PWD/opened/log.txt" "$work/un caffè.pdf"
sleep 20
cat opened/log.txt
pgrep -f "$work/Velina.app" > /dev/null
cat "$work/home/places.json"
grep -q "un caff" "$work/home/places.json"

# The printers have to be understood whatever the language of the system. Only how many: their names are nobody's business.
echo "printers: $(lpstat -e | wc -l), with a name: $(LC_ALL=C SOFTWARE=Velina LANG=C lpstat -l -p | grep -c '^printer ' || true)"
