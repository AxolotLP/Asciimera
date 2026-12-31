#!/usr/bin/env bash
# Baut ASCII-Wandler-x86_64.AppImage. Downloads werden in build/dl wiederverwendet.
set -euo pipefail
P=$(cd "$(dirname "$0")" && pwd); A=$P/build/AppDir; D=$P/build/dl
PYURL="https://github.com/astral-sh/python-build-standalone/releases/download/20261215/cpython-3.13.18%2B20261215-x86_64-unknown-linux-gnu-install_only_stripped.tar.gz"
PYSHA=ff74eb4cbfedf13968cb04545b4626bbcd1c05bf976f7dbaa625cb5143ef44b7
mkdir -p "$D"
[ -f "$D/python.tar.gz" ] || curl -fL -o "$D/python.tar.gz" "$PYURL"
echo "$PYSHA  $D/python.tar.gz" | sha256sum -c --quiet
[ -f "$D/appimagetool" ] || curl -fL -o "$D/appimagetool" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$D/appimagetool"

rm -rf "$A"; mkdir -p "$A/usr/lib/xcb" "$A/usr/app"
tar xzf "$D/python.tar.gz" -C "$A/usr"
PY=$A/usr/python/bin/python3; SP=$A/usr/python/lib/python3.13/site-packages
"$PY" -m pip install -q --disable-pip-version-check --only-binary :all: \
    PySide6-Essentials==6.12.1 PySide6-Addons==6.12.1 numpy==2.6.0 pillow==13.0.0 imageio-ffmpeg==0.8.2

mkdir -p "$A/usr/share/licenses"
cp -r "$P/LICENSE" "$P/THIRD_PARTY.md" "$P/licenses" "$A/usr/share/licenses/"

# Nicht benötigte Teile entfernen
find "$A/usr/python/bin" -mindepth 1 ! -name 'python3' ! -name 'python3.13' -delete
rm -rf "$SP"/pip "$SP"/pip-*
cd "$SP/PySide6"
find . -mindepth 1 -maxdepth 1 ! -name Qt ! -name '__init__.py' ! -name '_*.py' ! -name 'libpyside6.abi3*' \
    ! -name 'QtCore.abi3.so' ! -name 'QtGui.abi3.so' ! -name 'QtWidgets.abi3.so' ! -name 'QtDBus.abi3.so' \
    ! -name 'QtMultimedia.abi3.so' ! -name 'QtNetwork.abi3.so' -exec rm -rf {} +
cd Qt
find . -mindepth 1 -maxdepth 1 ! -name lib ! -name plugins ! -name translations -exec rm -rf {} +
find translations -type f ! -name 'qtbase_de.qm' -delete
cd plugins
for d in *; do case $d in
    platforms|platformthemes|platforminputcontexts|imageformats|iconengines|xcbglintegrations) ;;
    wayland-decoration-client|wayland-graphics-integration-client|wayland-shell-integration) ;;
    *) rm -rf "$d" ;;
esac; done
rm -f imageformats/libqpdf.so
find platforms -type f ! -name 'libqwayland*' ! -name 'libqxcb.so' ! -name 'libqoffscreen.so' -delete
cd ../lib
find "$SP/PySide6" "$SP/shiboken6" -name '*.so*' -not -path '*/Qt/lib/*' -exec ldd {} + 2>/dev/null \
    | grep -oE 'PySide6/Qt/lib/[^ ]+' | xargs -n1 basename | sort -u > "$P/build/keep.txt"
grep -q libQt6Widgets "$P/build/keep.txt"
for f in *; do grep -qxF "$f" "$P/build/keep.txt" || rm -rf "$f"; done

# Hilfsbibliotheken für X11, die auf manchen Systemen fehlen
cp -L /usr/lib/libxcb-{cursor,image,render-util}.so.0 /usr/lib/libxcb-util.so.1 "$A/usr/lib/xcb/"

cp "$P"/src/*.py "$P"/src/LiberationMono* "$A/usr/app/"
"$PY" - "$A/usr/app" <<'E'
import sys
from PIL import Image, ImageDraw, ImageFont
d = sys.argv[1]
im = Image.new("RGBA", (256, 256))
g = ImageDraw.Draw(im)
g.rounded_rectangle((8, 8, 248, 248), 48, fill="#141614")
f = ImageFont.truetype(d + "/LiberationMono-Bold.ttf", 92)
for r, line in enumerate((".:+", ":+#", "+#@")):
    for c, ch in enumerate(line):
        g.text((70 + c * 58, 66 + r * 62), ch, font=f, anchor="mm", fill=(0, 255, 90, 90 + 41 * (r + c)))
im.save(d + "/ascii-wandler.png")
E
cp "$A/usr/app/ascii-wandler.png" "$A/"; ln -s ascii-wandler.png "$A/.DirIcon"
cat > "$A/ascii-wandler.desktop" <<'E'
[Desktop Entry]
Type=Application
Name=ASCII-Wandler
Comment=Bilder und Videos in ASCII umwandeln
Exec=AppRun %f
Icon=ascii-wandler
Terminal=false
Categories=Graphics;AudioVideo;Video;
MimeType=image/png;image/jpeg;image/webp;image/gif;video/mp4;video/x-matroska;video/webm;video/quicktime;
StartupWMClass=ascii-wandler
E
cat > "$A/AppRun" <<'E'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
unset QT_PLUGIN_PATH PYTHONHOME PYTHONPATH
# Nur einspringen, wenn das System die Bibliothek nicht selbst hat
if ! PATH="$PATH:/sbin:/usr/sbin" ldconfig -p 2>/dev/null | grep -q 'libxcb-cursor\.so\.0'; then
    export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$HERE/usr/lib/xcb"
fi
exec "$HERE/usr/python/bin/python3" -E -s -B "$HERE/usr/app/main.py" "$@"
E
chmod +x "$A/AppRun"
desktop-file-validate "$A/ascii-wandler.desktop"
"$PY" -m compileall -q -f -j 0 -s "$A" -p / --invalidation-mode unchecked-hash "$A/usr/python/lib/python3.13" "$A/usr/app" >/dev/null || true
cd "$P"
ARCH=x86_64 "$D/appimagetool" --no-appstream "$A" "$P/build/neu.AppImage"
# Umbenennen statt überschreiben, damit eine laufende App nicht abstürzt
mv -f "$P/build/neu.AppImage" "$P/ASCII-Wandler-x86_64.AppImage"
