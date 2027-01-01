#!/usr/bin/env bash
# Install ENXIO-SERVER desktop entry, icons, and binaries for the current user.
# Usage: scripts/install-desktop.sh [archive-root-dir]   (default: repo/archive root)
set -euo pipefail

SRC="${1:-$(cd "$(dirname "$0")/.." && pwd)}"
BIN_DIR="$HOME/.local/bin"
ICON_BASE="$HOME/.local/share/icons/hicolor"
APPS_DIR="$HOME/.local/share/applications"

mkdir -p "$BIN_DIR" "$APPS_DIR"
for bin in enxio enxio-serverd enxio-app; do
  if [ -f "$SRC/$bin" ]; then
    install -m 0755 "$SRC/$bin" "$BIN_DIR/$bin"
  fi
done
for size in 32 64 128 256 512; do
  src_png="$SRC/assets/icons/enxio-$size.png"
  if [ -f "$src_png" ]; then
    dir="$ICON_BASE/${size}x${size}/apps"
    mkdir -p "$dir"
    install -m 0644 "$src_png" "$dir/enxio.png"
  fi
done
if [ -f "$SRC/assets/icons/enxio.ico" ]; then
  mkdir -p "$HOME/.local/share/icons"
  install -m 0644 "$SRC/assets/icons/enxio.ico" "$HOME/.local/share/icons/enxio.ico"
fi

DESKTOP_SRC="$SRC/packaging/enxio-app.desktop"
DESKTOP_DST="$APPS_DIR/enxio-app.desktop"
if [ -f "$DESKTOP_SRC" ]; then
  sed "s|^Exec=.*|Exec=$BIN_DIR/enxio-app|" "$DESKTOP_SRC" > "$DESKTOP_DST"
  chmod 0644 "$DESKTOP_DST"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$ICON_BASE" >/dev/null 2>&1 || true
fi

echo "installed: $BIN_DIR/{enxio,enxio-serverd,enxio-app}"
echo "desktop entry: $DESKTOP_DST"
echo "icons: $ICON_BASE/*/apps/enxio.png"
