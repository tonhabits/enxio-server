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
for need in enxio enxio-serverd enxio-app enxio-launcher VERSION README.md LICENSE CHANGELOG.md SHA256SUMS.txt examples/spec-100tb.json examples/router-inventory.json docs/VISION.md docs/assets/visions-architecture.gif docs/assets/visions-architecture.svg docs/assets/screenshot-cli.png docs/assets/screenshot-dashboard.png docs/assets/screenshot-gui.png docs/assets/screenshot-gui-audit.png docs/assets/cli-demo.webm docs/assets/cli-demo.mp4 docs/assets/cli-demo-poster.png assets/icons/enxio.ico assets/icons/enxio-256.png assets/icons/enxio-512.png packaging/enxio-app.desktop scripts/install-desktop.sh; do
  [ -s "$need" ] || { echo "missing $need in archive" >&2; exit 1; }
done
grep -q "docs/assets/screenshot-gui.png" README.md
grep -q "docs/assets/screenshot-gui-audit.png" README.md
gif_bytes=$(wc -c < docs/assets/visions-architecture.gif)
[ "$gif_bytes" -le 5242880 ] || { echo "GIF exceeds 5 MB in archive: $gif_bytes" >&2; exit 1; }
grep -q "docs/assets/visions-architecture.gif" README.md

echo "== checksum =="
sha256sum -c SHA256SUMS.txt

echo "== binaries =="
./enxio --version
./enxio-serverd --version
./enxio-app --version
./enxio-launcher --version

echo "== selfcheck =="
./enxio selfcheck

echo "== spec / router / capsule =="
./enxio spec validate examples/spec-100tb.json
./enxio spec validate examples/fleet-specs.json | tee "$TMP/spec-fleet.txt" | grep -q "^specs: 2"
grep -q "^spec: edge-sg os=linux spec_hash=" "$TMP/spec-fleet.txt"
./enxio spec validate examples/fleet-specs.json --json | grep -q '"spec_count":2'
./enxio spec show examples/spec-100tb.json | grep -q "SIMULATION"
./enxio spec plan examples/spec-100tb.json | tee "$TMP/plan.txt" | grep -q "^plan_hash: "
grep -q "^executed: false" "$TMP/plan.txt"
grep -q "^step: allocate-disk 100000 GB virtual quota" "$TMP/plan.txt"
grep -q "^reality: SIMULATION" "$TMP/plan.txt"
./enxio spec plan examples/spec-100tb.json --json | grep -q '"executed":false'
./enxio router verify examples/router-inventory.json
./enxio router plan examples/router-inventory.json | grep -q "executed=false"
./enxio router plan examples/router-inventory.json --json | tee "$TMP/router-plan.json" | grep -q '"plan_hash"'
grep -q '"executed":false' "$TMP/router-plan.json"
grep -q '"claim_class":"SIMULATION"' "$TMP/router-plan.json"
./enxio router simulate examples/router-inventory.json | tee "$TMP/router-sim.txt" | grep -q "^simulation_hash: "
grep -q "^simulated_connects: 2" "$TMP/router-sim.txt"
grep -q "^reality: SIMULATION" "$TMP/router-sim.txt"
./enxio router simulate examples/router-inventory.json --json | grep -q '"simulation_hash"'
./enxio router attest examples/router-inventory.json --out "$TMP/att.json" | grep -q "^reality: SIMULATION"
./enxio router check-attestation examples/router-inventory.json "$TMP/att.json" | grep -q "^ATTESTATION OK"
./enxio router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --dry-run | grep -q "^wrote: false"
./enxio router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --out "$TMP/reconf.json" >/dev/null
./enxio router diff examples/router-inventory.json "$TMP/reconf.json" | grep -q "^diff_hash: "
./enxio router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --out "$TMP/traced.json" --trace "$TMP/mut.trace" | grep -q "^trace: .* seq=1 head="
./enxio trace verify "$TMP/mut.trace" | grep -q "^records: 1"
./enxio router rollback examples/router-inventory.json "$TMP/traced.json" --out "$TMP/rollback.json" --trace "$TMP/mut.trace" | grep -q "^trace: .* seq=2 head="
./enxio trace verify "$TMP/mut.trace" | grep -q "^records: 2"
./enxio router rollback examples/router-inventory.json "$TMP/reconf.json" --out "$TMP/rollback.json" | grep -q "^verified: true"
./enxio router merge examples/router-inventory.json examples/router-inventory-extra.json --out "$TMP/ms-merged.json" --trace "$TMP/ms.trace" | grep -q "^trace: .* seq=1 head="
./enxio router split "$TMP/ms-merged.json" --tag pool-b --out-dir "$TMP/ms-split" --trace "$TMP/ms.trace" | grep -q "^trace: .* seq=2 head="
./enxio trace verify "$TMP/ms.trace" | grep -q "^records: 2"
./enxio router reconfigure "$TMP/reconf.json" "$TMP/rollback.json" --out "$TMP/restored.json" >/dev/null
./enxio router verify "$TMP/restored.json" | grep -q "ROUTER OK"
./enxio capsule plan examples/capsule.json --check api.example.com | grep -q "ALLOW"
./enxio capsule plan examples/capsule.json --check api.example.com --check-port 443 --json | tee "$TMP/capsule-plan.json" | grep -q '"policy_hash"'
grep -q '"network_default":"deny"' "$TMP/capsule-plan.json"
grep -q '"allowed":true,"target":"host:api.example.com"' "$TMP/capsule-plan.json"
./enxio capsule materialize examples/capsule.json --root "$TMP/caps"
AUDIT="$(find "$TMP/caps" -name audit.trace | head -1)"
./enxio trace verify "$AUDIT"
CAPDIR="$(dirname "$AUDIT")"
./enxio capsule verify "$CAPDIR" | tee "$TMP/capsule-verify.txt" | grep -q "^fingerprint_ok: true"
grep -q "^audit: OK records=1 head=" "$TMP/capsule-verify.txt"
grep -q "^capsule_hash: " "$TMP/capsule-verify.txt"
./enxio capsule verify "$CAPDIR" --json | grep -q '"capsule_hash"'
cp -r "$CAPDIR" "$TMP/capsule-bad"
sed -i 's/"materialize"/"tampered"/' "$TMP/capsule-bad/audit.trace"
if ./enxio capsule verify "$TMP/capsule-bad" >/dev/null 2>&1; then
  echo "tampered capsule must fail verify" >&2; exit 1
fi
export ENXIO_SECRET_SENTINEL=do-not-pass
./enxio capsule run "$CAPDIR" -- sh -c 'echo smoke > run.txt; env > env.txt' > "$TMP/capsule-run.txt"
grep -q "^CAPSULE RUN" "$TMP/capsule-run.txt"
grep -q "^exit_code: 0" "$TMP/capsule-run.txt"
grep -q "^audit: OK records=3 head=" "$TMP/capsule-run.txt"
grep -q "^reality: LOCAL EXECUTION" "$TMP/capsule-run.txt"
grep -q "^network_isolation: none" "$TMP/capsule-run.txt"
test -f "$CAPDIR/work/run.txt"
grep -q "ENXIO_CAPSULE=router-sandbox" "$CAPDIR/work/env.txt"
if grep -q "ENXIO_SECRET_SENTINEL" "$CAPDIR/work/env.txt"; then
  echo "capsule run must scrub inherited env" >&2; exit 1
fi
unset ENXIO_SECRET_SENTINEL
./enxio capsule verify "$CAPDIR" | tee "$TMP/capsule-verify-run.txt" | grep -q "^audit: OK records=3 head="
if ./enxio capsule run "$CAPDIR" -- >/dev/null 2>&1; then
  echo "capsule run without a command must fail" >&2; exit 1
fi
./enxio capsule capabilities > "$TMP/capsule-caps.txt"
grep -q "^CAPSULE CAPABILITIES" "$TMP/capsule-caps.txt"
grep -q "^env_scrub: available" "$TMP/capsule-caps.txt"
grep -q "^capabilities_hash: " "$TMP/capsule-caps.txt"
./enxio capsule capabilities --json | grep -q '"capabilities_hash"'
if unshare -rn -- true >/dev/null 2>&1; then
  ./enxio capsule run --net-none "$CAPDIR" -- sh -c 'echo net > net-marker.txt' > "$TMP/capsule-run-net.txt"
  grep -q "^network_isolation: linux user+net namespace via unshare -rn" "$TMP/capsule-run-net.txt"
  grep -q "^exit_code: 0" "$TMP/capsule-run-net.txt"
  test -f "$CAPDIR/work/net-marker.txt"
else
  if ./enxio capsule run --net-none "$CAPDIR" -- sh -c true >/dev/null 2>&1; then
    echo "capsule run --net-none must fail when user namespaces are unavailable" >&2; exit 1
  fi
fi
./enxio trace export "$AUDIT" --json | grep -q '"valid":true'
./enxio trace append "$TMP/smoke.trace" --kind smoke --payload 'release' | grep -q '^seq: 1'
./enxio trace verify "$TMP/smoke.trace" | grep -q '^records: 1'
./enxio spec --help | grep -q "^usage: enxio spec"
./enxio help router | grep -q "^usage: enxio router"
./enxio bench --count 120 --json > "$TMP/bench.json"
grep -q '"deterministic":true' "$TMP/bench.json"
grep -q '"specs":120' "$TMP/bench.json"
grep -q '"plan_steps":96' "$TMP/bench.json"

echo "== audit report =="
./enxio audit examples/spec-100tb.json examples/router-inventory.json | grep -q "^AUDIT REPORT"
./enxio audit examples/spec-100tb.json examples/router-inventory.json --json | tee "$TMP/audit.json" | grep -q '"audit_hash"'
grep -q '"inventory_attestation":"358772906698b5aa535285042a551fc210d57209a03639175696a9909ffc2df3"' "$TMP/audit.json"
grep -q '"reality":"SIMULATION"' "$TMP/audit.json"
mkdir -p "$TMP/audit-state"
cp examples/spec-100tb.json "$TMP/audit-state/spec.json"
cp examples/router-inventory.json "$TMP/audit-state/inventory.json"
./enxio audit --state-dir "$TMP/audit-state" --json > "$TMP/audit-state.json"
diff -u "$TMP/audit.json" "$TMP/audit-state.json"
./enxio audit --state-dir "$TMP/audit-state" | grep -q "^state_dir: "
./enxio vault refs examples/router-inventory.json | tee "$TMP/vault-refs.txt" | grep -q "^refs_hash: "
grep -q "^ref: vault:eu-1 uses=1" "$TMP/vault-refs.txt"
grep -q "^ref: vault:sg-1 uses=1" "$TMP/vault-refs.txt"
grep -q "^reality: REFERENCE CHECK" "$TMP/vault-refs.txt"
./enxio vault refs examples/router-inventory.json --json | grep -q '"refs_hash"'
./enxio vault refs --help | grep -q "^usage: enxio vault refs"
./enxio vault init "$TMP/vault.json" | grep -q "^VAULT INITIALIZED"
cat > "$TMP/vault.json" <<'JSON'
{"secrets":{"eu-1":"s3cr3t-a","sg-1":"s3cr3t-b"},"version":1}
JSON
chmod 600 "$TMP/vault.json"
./enxio vault check "$TMP/vault.json" examples/router-inventory.json | tee "$TMP/vault-check.txt" | grep -q "^check_hash: "
grep -q "^present: 2" "$TMP/vault-check.txt"
grep -q "^missing: 0" "$TMP/vault-check.txt"
if grep -q "s3cr3t" "$TMP/vault-check.txt"; then
  echo "vault check leaked a secret value" >&2; exit 1
fi
./enxio vault check "$TMP/vault.json" examples/router-inventory.json --json | grep -q '"check_hash"'

echo "== daemon + app =="
./enxio-serverd --state-dir "$TMP/state" --ticks 2 --interval-ms 0
./enxio daemon status --state-dir "$TMP/state" | grep -q "trace: OK records=2"
./enxio-app --once --state-dir "$TMP/state" | grep -q "Exodus Router"
cp examples/spec-small.json "$TMP/state/spec.json"
cp examples/router-inventory.json "$TMP/state/inventory.json"
./enxio-app --once --page fleet --state-dir "$TMP/state" | tee "$TMP/app-fleet.txt" | grep -q "ENXIO-SERVER - fleet view"
./enxio-app --once --page help --state-dir "$TMP/state" | grep -q "ENXIO-SERVER - help & about"
grep -q "claim=SIMULATION" "$TMP/app-fleet.txt"
grep -q "inventory: 2 nodes" "$TMP/app-fleet.txt"
./enxio audit --state-dir "$TMP/state" --json > "$TMP/audit-daemon.json"
grep -q '"trace_valid":true' "$TMP/audit-daemon.json"
grep -q '"trace_records":2' "$TMP/audit-daemon.json"
./enxio audit --state-dir "$TMP/state" | grep -q "^trace: OK records=2 head="
./enxio-app --once --page audit --state-dir "$TMP/state" | tee "$TMP/app-audit.txt" | grep -q "ENXIO-SERVER - audit view"
grep -q "trace    : OK records=2 head=" "$TMP/app-audit.txt"
APP_HASH="$(awk '/^audit    : /{print $3}' "$TMP/app-audit.txt")"
[ -n "$APP_HASH" ] || { echo "app audit view missing audit_hash" >&2; exit 1; }
grep -q "\"audit_hash\":\"$APP_HASH\"" "$TMP/audit-daemon.json"
./enxio doctor --state-dir "$TMP/state" | tee "$TMP/doctor.txt" | grep -q "^summary: ok=5 warn=0 fail=0"
grep -q "^ok: audit (audit_hash=" "$TMP/doctor.txt"
grep -q "^doctor_hash: " "$TMP/doctor.txt"
./enxio doctor --state-dir "$TMP/state" --json | grep -q '"doctor_hash"'

echo "== desktop GUI smoke =="
if command -v xvfb-run >/dev/null 2>&1; then
  GUI_OUT="$(xvfb-run -a ./enxio-app --gui --gui-exit-after-ms 2000 --state-dir "$TMP/state")"
  echo "$GUI_OUT"
  echo "$GUI_OUT" | grep -q "gui window created"
  GUI_LIGHT="$(xvfb-run -a ./enxio-app --gui --theme light --font-scale 2 --page help --gui-exit-after-ms 1500 --state-dir "$TMP/state")"
  echo "$GUI_LIGHT"
  echo "$GUI_LIGHT" | grep -q "theme=light font_scale=2 page=help"
  GUI_FLEET="$(xvfb-run -a ./enxio-app --gui --page fleet --gui-exit-after-ms 1500 --state-dir "$TMP/state")"
  echo "$GUI_FLEET"
  echo "$GUI_FLEET" | grep -q "page=fleet"
  GUI_AUDIT="$(xvfb-run -a ./enxio-app --gui --page audit --gui-exit-after-ms 1500 --state-dir "$TMP/state")"
  echo "$GUI_AUDIT"
  echo "$GUI_AUDIT" | grep -q "page=audit"
  echo "gui smoke ok"
else
  echo "xvfb-run not available; skipping GUI smoke"
fi

echo "== version manager from archive =="
VM_HOME="$TMP/vmhome"
mkdir -p "$VM_HOME/data"
echo '{"keep":true}' > "$VM_HOME/data/user.json"
ENXIO_HOME="$VM_HOME" ./enxio vm install . | tee "$TMP/vm-install.txt"
grep -q "INSTALLED version=$(cat VERSION)" "$TMP/vm-install.txt"
ENXIO_HOME="$VM_HOME" ./enxio vm current | grep -q "$(cat VERSION)"
ENXIO_HOME="$VM_HOME" ./enxio vm list | grep -q "path=$VM_HOME/versions/"
ENXIO_HOME="$VM_HOME" ./enxio vm reinstall "$(cat VERSION)" --from . | grep -q "data_preserved=true"
grep -q '"keep":true' "$VM_HOME/data/user.json"
if ENXIO_HOME="$VM_HOME" ./enxio vm remove "$(cat VERSION)" >/dev/null 2>&1; then
  echo "removing the active version must fail" >&2; exit 1
fi
ENXIO_HOME="$VM_HOME" ./enxio-launcher launch app --once | grep -q "ENXIO-SERVER"
ENXIO_HOME="$VM_HOME" ./enxio vm verify | grep -q "VERIFY OK version=$(cat VERSION)"
echo tampered >> "$VM_HOME/versions/$(cat VERSION)/enxio-app"
if ENXIO_HOME="$VM_HOME" ./enxio vm verify >/dev/null 2>&1; then
  echo "tampered binary must fail vm verify" >&2; exit 1
fi
if ENXIO_HOME="$VM_HOME" ./enxio-launcher launch app --once >/dev/null 2>&1; then
  echo "launcher must refuse tampered version" >&2; exit 1
fi
echo "version manager smoke ok"

echo "SMOKE RELEASE OK: $ARCHIVE"
