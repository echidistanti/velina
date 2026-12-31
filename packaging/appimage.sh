#!/usr/bin/env bash
# Makes the AppImage from target/release/velina. It carries where to look for updates ("gh-releases-zsync": the GitHub
# releases of this repository), so Gear Lever and the like see a new release and fetch only what changed. The .zsync file
# written beside it has to be attached to the release as well.
set -euo pipefail
v="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
rm -rf AppDir dist
mkdir -p AppDir/usr/bin AppDir/usr/share/icons/hicolor/256x256/apps dist
cp target/release/velina AppDir/usr/bin/
# Not every system has these, and without them the program does not start. The path is an RPATH and not a RUNPATH, so
# that the libraries find each other too.
mkdir -p AppDir/usr/lib
for l in libxkbcommon.so.0:libxkbcommon0 libxkbcommon-x11.so.0:libxkbcommon-x11-0 libxcb-xkb.so.1:libxcb-xkb1; do
  cp -L "/usr/lib/x86_64-linux-gnu/${l%%:*}" AppDir/usr/lib/
  mkdir -p "AppDir/usr/share/doc/${l##*:}"
  cp -L "/usr/share/doc/${l##*:}/copyright" "AppDir/usr/share/doc/${l##*:}/"
done
# The licences of all that is inside: they ask to go along with it.
mkdir -p AppDir/usr/share/doc/velina
cp LICENSE-MIT LICENSE-APACHE NOTICE AppDir/usr/share/doc/velina/
python3 packaging/licences.py AppDir/usr/share/doc/velina/THIRD-PARTY.txt x86_64-unknown-linux-gnu
patchelf --force-rpath --set-rpath '$ORIGIN/../lib' AppDir/usr/bin/velina
sed "s/^Type=Application$/Type=Application\nX-AppImage-Version=$v/" packaging/velina.desktop > AppDir/velina.desktop
cp assets/icon-256.png AppDir/velina.png
cp assets/icon-256.png AppDir/usr/share/icons/hicolor/256x256/apps/velina.png
ln -s usr/bin/velina AppDir/AppRun
# Always the same tools, checked: what they are made of ends up on the computers of others.
github=https://github.com/AppImage
curl -fsSL -o appimagetool $github/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
curl -fsSL -o runtime $github/type2-runtime/releases/download/20251108/runtime-x86_64
sha256sum -c <<'SUMS'
ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0  appimagetool
2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  runtime
SUMS
chmod +x appimagetool
name="Velina-$v-x86_64.AppImage"
(cd dist && ARCH=x86_64 ../appimagetool --appimage-extract-and-run --runtime-file ../runtime \
  -u "gh-releases-zsync|echidistanti|velina|latest|Velina-*-x86_64.AppImage.zsync" ../AppDir "$name")
test -f "dist/$name.zsync"
