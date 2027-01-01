#!/usr/bin/env bash
# Smoke test an ENXIO-SERVER Linux release archive (not a local build).
set -euo pipefail

ARCHIVE="${1:?usage: smoke-release.sh <enxio-*-linux-x86_64.tar.gz>}"
[ -f "$ARCHIVE" ] || { echo "archive not found: $ARCHIVE" >&2; exit 1; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
tar -xzf "$ARCHIVE" -C "$TMP"
DIR="$(find "$TMP" -maxdepth 1 -mindepth 1 -type d | head -1)"
echo "extracted: $DIR"
cd "$DIR"

echo "== archive contents =="
ls -la
for need in enxio enxio-serverd enxio-app README.md LICENSE CHANGELOG.md SHA256SUMS.txt examples/spec-100tb.json examples/router-inventory.json docs/VISION.md docs/assets/visions-architecture.gif docs/assets/visions-architecture.svg docs/assets/screenshot-cli.png docs/assets/screenshot-dashboard.png docs/assets/cli-demo.webm docs/assets/cli-demo.mp4 docs/assets/cli-demo-poster.png assets/icons/enxio.ico assets/icons/enxio-256.png assets/icons/enxio-512.png packaging/enxio-app.desktop scripts/install-desktop.sh; do
  [ -s "$need" ] || { echo "missing $need in archive" >&2; exit 1; }
done
gif_bytes=$(wc -c < docs/assets/visions-architecture.gif)
[ "$gif_bytes" -le 5242880 ] || { echo "GIF exceeds 5 MB in archive: $gif_bytes" >&2; exit 1; }
grep -q "docs/assets/visions-architecture.gif" README.md

echo "== checksum =="
sha256sum -c SHA256SUMS.txt

echo "== binaries =="
./enxio --version
./enxio-serverd --version
./enxio-app --version

echo "== selfcheck =="
./enxio selfcheck

echo "== spec / router / capsule =="
./enxio spec validate examples/spec-100tb.json
./enxio spec show examples/spec-100tb.json | grep -q "SIMULATION"
./enxio router verify examples/router-inventory.json
./enxio router plan examples/router-inventory.json | grep -q "executed=false"
./enxio capsule plan examples/capsule.json --check api.example.com | grep -q "ALLOW"
./enxio capsule materialize examples/capsule.json --root "$TMP/caps"
AUDIT="$(find "$TMP/caps" -name audit.trace | head -1)"
./enxio trace verify "$AUDIT"

echo "== daemon + app =="
./enxio-serverd --state-dir "$TMP/state" --ticks 2 --interval-ms 0
./enxio daemon status --state-dir "$TMP/state" | grep -q "trace: OK records=2"
./enxio-app --once --state-dir "$TMP/state" | grep -q "Exodus Router"

echo "== desktop GUI smoke =="
if command -v xvfb-run >/dev/null 2>&1; then
  GUI_OUT="$(xvfb-run -a ./enxio-app --gui --gui-exit-after-ms 2000 --state-dir "$TMP/state")"
  echo "$GUI_OUT"
  echo "$GUI_OUT" | grep -q "gui window created"
  echo "gui smoke ok"
else
  echo "xvfb-run not available; skipping GUI smoke"
fi

echo "SMOKE RELEASE OK: $ARCHIVE"
