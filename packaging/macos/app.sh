#!/usr/bin/env bash
# Makes Velina.app from target/release/velina, and the zip of it for the release. For a Mac: sips and iconutil make the
# icon, codesign gives an ad hoc signature (there is no developer certificate, so macOS asks once before the first start)
# and ditto writes the zip without breaking it.
set -euo pipefail
v="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
app="$work/Velina.app"
rm -rf dist
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/velina.iconset" dist
cp target/release/velina "$app/Contents/MacOS/"
sed "s/@VERSION@/$v/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
# The licences of all that is inside: they ask to go along with it.
cp LICENSE-MIT LICENSE-APACHE NOTICE "$app/Contents/Resources/"
python3 packaging/licences.py "$app/Contents/Resources/THIRD-PARTY.txt" aarch64-apple-darwin
# The picture has already the margins Apple wants around the tile.
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon-macos-1024.png --out "$work/velina.iconset/icon_${s}x${s}.png" > /dev/null
  sips -z $((s * 2)) $((s * 2)) assets/icon-macos-1024.png --out "$work/velina.iconset/icon_${s}x${s}@2x.png" > /dev/null
done
iconutil -c icns "$work/velina.iconset" -o "$app/Contents/Resources/velina.icns"
codesign --force --sign - "$app"
ditto -c -k --keepParent "$app" "dist/Velina-$v-macos-arm64.zip"
