#!/usr/bin/env bash
# Builds UrnavJarvis-x86_64.AppImage (urnav-ui + urnav-config + embedded Freefall engine).
# Pass --no-pipewire to skip libpipewire-0.3 linkage.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT="$ROOT/dist/appimage"
APPDIR="$OUT/UrnavJarvis.AppDir"
FEATURES="--features urnav-platform-linux/pipewire"
[ "${1:-}" = "--no-pipewire" ] && FEATURES=""

if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
  echo "build-appimage.sh supports Linux x86_64 only" >&2
  exit 2
fi

echo "[1/3] Building release binaries (LTO + strip)..."
# shellcheck disable=SC2086
cargo build --release --manifest-path "$ROOT/Cargo.toml" -p urnav-ui -p urnav-config $FEATURES

echo "[2/3] Staging AppDir..."
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/scalable/apps"
cp "$ROOT/target/release/urnav-ui" "$APPDIR/usr/bin/"
cp "$ROOT/target/release/urnav-config" "$APPDIR/usr/bin/"
cp "$ROOT/packaging/linux/urnav-jarvis.desktop" "$APPDIR/"
cp "$ROOT/packaging/linux/urnav-jarvis.desktop" "$APPDIR/usr/share/applications/"
cp "$ROOT/packaging/linux/urnav-jarvis.svg" "$APPDIR/"
cp "$ROOT/packaging/linux/urnav-jarvis.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/"

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="$HERE/usr/bin:$PATH"
exec "$HERE/usr/bin/urnav-ui" "$@"
EOF
chmod +x "$APPDIR/AppRun"

echo "[3/3] Packaging..."
if command -v appimagetool >/dev/null 2>&1; then
  mkdir -p "$OUT"
  appimagetool "$APPDIR" "$OUT/UrnavJarvis-x86_64.AppImage"
  echo "Created $OUT/UrnavJarvis-x86_64.AppImage"
else
  echo "AppDir staged at $APPDIR (install appimagetool to compress into .AppImage)"
fi
