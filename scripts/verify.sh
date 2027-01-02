#!/usr/bin/env bash
# ENXIO-SERVER verification suite: tests + CLI smoke + determinism checks.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== cargo test --workspace =="
cargo test --workspace --locked

echo "== cargo build --workspace =="
cargo build --workspace --locked

BIN_DIR="${CARGO_TARGET_DIR:-target}/debug"
ENXIO="$BIN_DIR/enxio"
SERVERD="$BIN_DIR/enxio-serverd"
APP="$BIN_DIR/enxio-app"
LAUNCHER="$BIN_DIR/enxio-launcher"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "== version =="
"$ENXIO" --version
"$SERVERD" --version
"$APP" --version
"$LAUNCHER" --version

echo "== selfcheck =="
"$ENXIO" selfcheck | tee "$TMP/selfcheck1.txt"
"$ENXIO" selfcheck > "$TMP/selfcheck2.txt"
diff -u "$TMP/selfcheck1.txt" "$TMP/selfcheck2.txt"

echo "== engineered vps spec =="
"$ENXIO" spec validate examples/spec-100tb.json
"$ENXIO" spec show examples/spec-100tb.json > "$TMP/spec1.txt"
"$ENXIO" spec show examples/spec-100tb.json > "$TMP/spec2.txt"
diff -u "$TMP/spec1.txt" "$TMP/spec2.txt"
grep -q "SIMULATION" "$TMP/spec1.txt"
"$ENXIO" spec validate examples/spec-small.json
"$ENXIO" spec diff examples/spec-100tb.json examples/spec-100tb.json > "$TMP/spec-diff-same.txt"
grep -q "changes: 0" "$TMP/spec-diff-same.txt"
"$ENXIO" spec diff examples/spec-100tb.json examples/spec-small.json > "$TMP/spec-diff-1.txt"
"$ENXIO" spec diff examples/spec-100tb.json examples/spec-small.json > "$TMP/spec-diff-2.txt"
diff -u "$TMP/spec-diff-1.txt" "$TMP/spec-diff-2.txt"
grep -qE "changes: [1-9]" "$TMP/spec-diff-1.txt"
grep -q "diff_hash: " "$TMP/spec-diff-1.txt"
"$ENXIO" spec quota examples/fleet-specs.json > "$TMP/quota1.txt"
"$ENXIO" spec quota examples/fleet-specs.json > "$TMP/quota2.txt"
diff -u "$TMP/quota1.txt" "$TMP/quota2.txt"
grep -q "specs: 2" "$TMP/quota1.txt"
grep -q "raw: disk=240 GB ram=12 GB vram=0 GB nvme=120 GB" "$TMP/quota1.txt"
grep -q "over_target: false" "$TMP/quota1.txt"
"$ENXIO" spec quota examples/spec-100tb.json examples/spec-100tb.json | grep -q "over_target: true"
"$ENXIO" spec show examples/spec-100tb.json --json > "$TMP/spec-show.json"
grep -q '"capacity"' "$TMP/spec-show.json"
"$ENXIO" spec diff examples/spec-100tb.json examples/spec-small.json --json > "$TMP/spec-diff.json"
grep -q '"diff_hash"' "$TMP/spec-diff.json"
"$ENXIO" spec quota examples/fleet-specs.json --json > "$TMP/spec-quota.json"
grep -q '"fleet_hash"' "$TMP/spec-quota.json"
echo "== spec validate fleet (v0.27.0) =="
"$ENXIO" spec validate examples/fleet-specs.json | tee "$TMP/spec-validate-fleet.txt"
grep -q '^SPEC OK' "$TMP/spec-validate-fleet.txt"
grep -q '^specs: 2' "$TMP/spec-validate-fleet.txt"
grep -q '^spec: edge-sg os=linux spec_hash=' "$TMP/spec-validate-fleet.txt"
grep -q '^spec: edge-eu os=linux spec_hash=' "$TMP/spec-validate-fleet.txt"
grep -q '^claim: SIMULATION' "$TMP/spec-validate-fleet.txt"
"$ENXIO" spec validate examples/fleet-specs.json --json > "$TMP/spec-validate-fleet.json"
grep -q '"valid":true' "$TMP/spec-validate-fleet.json"
grep -q '"spec_count":2' "$TMP/spec-validate-fleet.json"
grep -q '"claim_class":"SIMULATION"' "$TMP/spec-validate-fleet.json"
grep -q '"name":"edge-sg"' "$TMP/spec-validate-fleet.json"
if "$ENXIO" spec plan examples/fleet-specs.json > "$TMP/spec-plan-fleet.txt" 2>&1; then
  echo "spec plan on a fleet manifest must fail with a hint" >&2; exit 1
fi
grep -q 'expects a single spec file' "$TMP/spec-plan-fleet.txt"
if "$ENXIO" spec show examples/fleet-specs.json >/dev/null 2>&1; then
  echo "spec show on a fleet manifest must fail with a hint" >&2; exit 1
fi
echo "== spec plan (v0.15.0) =="
"$ENXIO" spec plan examples/spec-100tb.json > "$TMP/plan1.txt"
"$ENXIO" spec plan examples/spec-100tb.json > "$TMP/plan2.txt"
diff -u "$TMP/plan1.txt" "$TMP/plan2.txt"
grep -q '^PROVISION PLAN' "$TMP/plan1.txt"
grep -q '^executed: false' "$TMP/plan1.txt"
grep -q '^step: allocate-disk 100000 GB virtual quota (cap 100000 GB)' "$TMP/plan1.txt"
grep -q '^step: os-profile linux profile' "$TMP/plan1.txt"
grep -q '^reality: SIMULATION' "$TMP/plan1.txt"
grep -q '^plan_hash: ' "$TMP/plan1.txt"
"$ENXIO" spec plan examples/spec-100tb.json --json > "$TMP/plan1.json"
"$ENXIO" spec plan examples/spec-100tb.json --json > "$TMP/plan2.json"
diff -u "$TMP/plan1.json" "$TMP/plan2.json"
grep -q '"executed":false' "$TMP/plan1.json"
grep -q '"plan_hash"' "$TMP/plan1.json"
grep -q '"claim_class":"SIMULATION"' "$TMP/plan1.json"
"$ENXIO" spec plan examples/spec-small.json --json > "$TMP/plan-small.json"
if diff -q "$TMP/plan1.json" "$TMP/plan-small.json" >/dev/null; then
  echo "different specs must produce different plan hashes" >&2; exit 1
fi
cat > "$TMP/bad-spec.json" <<'JSON'
{"name":"bad-spec","capacity":{"disk_gb":10,"ram_gb":1,"vram_gb":0,"nvme_gb":0},"os":"linux","ports":[{"name":"a","mode":"ingress","port":443,"protocol":"tcp"},{"name":"b","mode":"ingress","port":443,"protocol":"tcp"}],"labels":{"Bad Key":"x"}}
JSON
if "$ENXIO" spec plan "$TMP/bad-spec.json" > "$TMP/bad-plan-out.txt" 2>&1; then
  echo "spec plan on invalid spec must fail" >&2; exit 1
fi
if "$ENXIO" spec plan > "$TMP/no-plan-out.txt" 2>&1; then
  echo "spec plan without a file must fail" >&2; exit 1
fi
if "$ENXIO" spec validate "$TMP/bad-spec.json" > "$TMP/bad-spec-out.txt" 2>&1; then
  echo "invalid spec must be rejected" >&2; exit 1
fi
grep -q "port conflict" "$TMP/bad-spec-out.txt"
grep -q "label key" "$TMP/bad-spec-out.txt"
grep -q "(hint:" "$TMP/bad-spec-out.txt"
cat > "$TMP/dup-fleet.json" <<'JSON'
{"name":"dup","specs":[
 {"name":"edge-sg","capacity":{"disk_gb":10,"ram_gb":1,"vram_gb":0,"nvme_gb":5},"os":"linux","ports":[]},
 {"name":"edge-sg","capacity":{"disk_gb":20,"ram_gb":2,"vram_gb":0,"nvme_gb":10},"os":"windows","ports":[]}
]}
JSON
if "$ENXIO" spec validate "$TMP/dup-fleet.json" > "$TMP/dup-fleet-out.txt" 2>&1; then
  echo "fleet manifest with duplicate spec names must be rejected" >&2; exit 1
fi
grep -q "duplicate spec name" "$TMP/dup-fleet-out.txt"
grep -q "(hint: give each spec a unique name)" "$TMP/dup-fleet-out.txt"
if "$ENXIO" spec quota "$TMP/dup-fleet.json" >/dev/null 2>&1; then
  echo "spec quota on duplicate-name fleet must fail" >&2; exit 1
fi

echo "== per-subcommand help (Q18) =="
for cmd in spec capsule router trace daemon vm bench audit vault; do
  "$ENXIO" "$cmd" --help > "$TMP/help-$cmd.txt"
  grep -q "^usage: enxio $cmd" "$TMP/help-$cmd.txt"
  "$ENXIO" help "$cmd" > "$TMP/help2-$cmd.txt"
  diff -u "$TMP/help-$cmd.txt" "$TMP/help2-$cmd.txt"
done
if "$ENXIO" help bogus >/dev/null 2>&1; then
  echo "unknown help topic must be rejected" >&2; exit 1
fi

echo "== exodus router =="
"$ENXIO" router verify examples/router-inventory.json
"$ENXIO" router verify examples/router-inventory.json > "$TMP/router1.txt"
"$ENXIO" router verify examples/router-inventory.json > "$TMP/router2.txt"
diff -u "$TMP/router1.txt" "$TMP/router2.txt"
"$ENXIO" router plan examples/router-inventory.json | tee "$TMP/router-plan.txt"
grep -q "executed=false" "$TMP/router-plan.txt"
echo "== router plan --json (v0.16.0) =="
"$ENXIO" router plan examples/router-inventory.json --json > "$TMP/router-plan1.json"
"$ENXIO" router plan examples/router-inventory.json --json > "$TMP/router-plan2.json"
diff -u "$TMP/router-plan1.json" "$TMP/router-plan2.json"
grep -q '"executed":false' "$TMP/router-plan1.json"
grep -q '"claim_class":"SIMULATION"' "$TMP/router-plan1.json"
grep -q '"plan_hash"' "$TMP/router-plan1.json"
grep -q '"auth_ref":"vault:' "$TMP/router-plan1.json"
grep -q '"health_score":100' "$TMP/router-plan1.json"
"$ENXIO" router plan examples/router-inventory-extra.json --json > "$TMP/router-plan-extra.json"
if diff -q "$TMP/router-plan1.json" "$TMP/router-plan-extra.json" >/dev/null; then
  echo "different inventories must produce different router plan hashes" >&2; exit 1
fi

echo "== router simulate (v0.20.0) =="
"$ENXIO" router simulate examples/router-inventory.json | tee "$TMP/router-sim.txt"
grep -q '^ROUTER SIMULATE' "$TMP/router-sim.txt"
grep -q '^connector: mock-loopback' "$TMP/router-sim.txt"
grep -q '^executed: false' "$TMP/router-sim.txt"
grep -q '^simulate: node=eu-1 outcome=would-connect executed=false' "$TMP/router-sim.txt"
grep -q '^simulate: node=sg-1 outcome=would-connect executed=false' "$TMP/router-sim.txt"
grep -q '^detail: node=eu-1 host=eu1.example.com port=22 user=ops auth_ref=vault:eu-1' "$TMP/router-sim.txt"
grep -q '^simulated_connects: 2' "$TMP/router-sim.txt"
grep -q '^reality: SIMULATION' "$TMP/router-sim.txt"
grep -q '^simulation_hash: ' "$TMP/router-sim.txt"
"$ENXIO" router simulate examples/router-inventory.json --json > "$TMP/router-sim1.json"
"$ENXIO" router simulate examples/router-inventory.json --json > "$TMP/router-sim2.json"
diff -u "$TMP/router-sim1.json" "$TMP/router-sim2.json"
grep -q '"connector":"mock-loopback"' "$TMP/router-sim1.json"
grep -q '"executed":false' "$TMP/router-sim1.json"
grep -q '"simulated_connects":2' "$TMP/router-sim1.json"
grep -q '"claim_class":"SIMULATION"' "$TMP/router-sim1.json"
grep -q '"simulation_hash"' "$TMP/router-sim1.json"
"$ENXIO" router simulate examples/router-inventory-extra.json --json > "$TMP/router-sim-extra.json"
if diff -q "$TMP/router-sim1.json" "$TMP/router-sim-extra.json" >/dev/null; then
  echo "different inventories must produce different router simulation hashes" >&2; exit 1
fi
if "$ENXIO" router simulate >/dev/null 2>&1; then
  echo "router simulate without a manifest must fail" >&2; exit 1
fi
"$ENXIO" router merge examples/router-inventory.json examples/router-inventory-extra.json --out "$TMP/merged.json"
"$ENXIO" router verify "$TMP/merged.json"
"$ENXIO" router split "$TMP/merged.json" --tag pool-b --out-dir "$TMP/split"
"$ENXIO" router verify "$TMP/split/selected.json"
"$ENXIO" router verify "$TMP/split/rest.json"
"$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --out "$TMP/reconfigured.json"
"$ENXIO" router verify "$TMP/reconfigured.json"
"$ENXIO" router attest examples/router-inventory.json --out "$TMP/att.json" | tee "$TMP/attest.txt"
grep -q '^attestation: ' "$TMP/attest.txt"
grep -q '^reality: SIMULATION' "$TMP/attest.txt"
"$ENXIO" router check-attestation examples/router-inventory.json "$TMP/att.json" | tee "$TMP/check-att.txt"
grep -q '^ATTESTATION OK' "$TMP/check-att.txt"
"$ENXIO" router attest examples/router-inventory.json --nonce nonce-1 --out "$TMP/att-nonce.json" >/dev/null
grep -q '"challenge":"nonce-1"' "$TMP/att-nonce.json"
cp "$TMP/att.json" "$TMP/att-bad.json"
sed -i 's/"opt_in_nodes":2/"opt_in_nodes":1/' "$TMP/att-bad.json"
if "$ENXIO" router check-attestation examples/router-inventory.json "$TMP/att-bad.json" > "$TMP/att-bad-out.txt" 2>&1; then
  echo "tampered attestation must be rejected" >&2; exit 1
fi
grep -q "ATTESTATION INVALID" "$TMP/att-bad-out.txt"

echo "== router reconfigure dry-run (preview) =="
"$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --dry-run | tee "$TMP/reconf-dry.txt"
grep -q '^ROUTER RECONFIGURE (dry-run)' "$TMP/reconf-dry.txt"
grep -q '^diff_hash: ' "$TMP/reconf-dry.txt"
grep -q '^wrote: false' "$TMP/reconf-dry.txt"
if "$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --dry-run --out "$TMP/dry-out.json" >/dev/null && [ -f "$TMP/dry-out.json" ]; then
  echo "dry-run must not write output file" >&2; exit 1
fi
if "$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json >/dev/null 2>&1; then
  echo "reconfigure without --out or --dry-run must fail" >&2; exit 1
fi

echo "== router plan diff + rollback (Sprint 2) =="
"$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --out "$TMP/reconf-for-diff.json"
"$ENXIO" router diff examples/router-inventory.json "$TMP/reconf-for-diff.json" | tee "$TMP/router-diff.txt"
grep -q '^ROUTER DIFF' "$TMP/router-diff.txt"
grep -q '^changed: [1-9]' "$TMP/router-diff.txt"
grep -q '^diff_hash: ' "$TMP/router-diff.txt"
"$ENXIO" router diff examples/router-inventory.json "$TMP/reconf-for-diff.json" --json > "$TMP/router-diff.json"
grep -q '"diff_hash"' "$TMP/router-diff.json"
grep -q '"changed"' "$TMP/router-diff.json"
"$ENXIO" router rollback examples/router-inventory.json "$TMP/reconf-for-diff.json" --out "$TMP/rollback.json" | tee "$TMP/router-rollback.txt"
grep -q '^verified: true' "$TMP/router-rollback.txt"
"$ENXIO" router reconfigure "$TMP/reconf-for-diff.json" "$TMP/rollback.json" --out "$TMP/restored.json"
"$ENXIO" router verify "$TMP/restored.json" | tee "$TMP/restored-verify.txt"
grep -q "attestation: $(grep -o 'attestation: [0-9a-f]*' "$TMP/router1.txt" | head -1 | cut -d' ' -f2)" "$TMP/restored-verify.txt"

echo "== provenance: --trace on reconfigure/rollback (v0.11.0) =="
"$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --out "$TMP/prov-changed.json" --trace "$TMP/mut.trace" | tee "$TMP/mut-reconf.txt"
grep -q '^trace: .* seq=1 head=' "$TMP/mut-reconf.txt"
grep -q '^diff_hash: ' "$TMP/mut-reconf.txt"
"$ENXIO" trace verify "$TMP/mut.trace" | grep -q '^records: 1'
"$ENXIO" router rollback examples/router-inventory.json "$TMP/prov-changed.json" --out "$TMP/prov-rb.json" --trace "$TMP/mut.trace" | tee "$TMP/mut-rb.txt"
grep -q '^trace: .* seq=2 head=' "$TMP/mut-rb.txt"
"$ENXIO" trace verify "$TMP/mut.trace" | grep -q '^records: 2'
"$ENXIO" trace export "$TMP/mut.trace" --json > "$TMP/mut-export.json"
grep -q '"kind":"reconfigure"' "$TMP/mut-export.json"
grep -q '"kind":"rollback"' "$TMP/mut-export.json"
cp "$TMP/mut.trace" "$TMP/tampered.trace"
sed -i 's/"kind":"reconfigure"/"kind":"tampered"/' "$TMP/tampered.trace"
if "$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --out "$TMP/should-not-exist.json" --trace "$TMP/tampered.trace" >/dev/null 2>&1; then
  echo "reconfigure with tampered trace must fail" >&2; exit 1
fi
[ ! -f "$TMP/should-not-exist.json" ] || { echo "invalid trace must abort before writing" >&2; exit 1; }

echo "== provenance: --trace on merge/split (v0.11.1) =="
"$ENXIO" router merge examples/router-inventory.json examples/router-inventory-extra.json --out "$TMP/ms-merged.json" --trace "$TMP/ms.trace" | tee "$TMP/ms-merge.txt"
grep -q '^trace: .* seq=1 head=' "$TMP/ms-merge.txt"
grep -q '^diff_hash: ' "$TMP/ms-merge.txt"
"$ENXIO" router split "$TMP/ms-merged.json" --tag pool-b --out-dir "$TMP/ms-split" --trace "$TMP/ms.trace" | tee "$TMP/ms-split.txt"
grep -q '^trace: .* seq=2 head=' "$TMP/ms-split.txt"
"$ENXIO" trace verify "$TMP/ms.trace" | tee "$TMP/ms-verify.txt"
grep -q '^records: 2' "$TMP/ms-verify.txt"
"$ENXIO" trace export "$TMP/ms.trace" --json > "$TMP/ms-export.json"
grep -q '"kind":"merge"' "$TMP/ms-export.json"
grep -q '"kind":"split"' "$TMP/ms-export.json"
cp "$TMP/ms.trace" "$TMP/ms-bad.trace"
sed -i 's/"kind":"merge"/"kind":"tampered"/' "$TMP/ms-bad.trace"
if "$ENXIO" router merge examples/router-inventory.json examples/router-inventory-extra.json --out "$TMP/ms-should-not-exist.json" --trace "$TMP/ms-bad.trace" >/dev/null 2>&1; then
  echo "merge with tampered trace must fail" >&2; exit 1
fi
[ ! -f "$TMP/ms-should-not-exist.json" ] || { echo "invalid trace must abort merge before writing" >&2; exit 1; }

echo "== provenance: reconfigure -> trace append -> trace export =="
"$ENXIO" router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --dry-run > "$TMP/prov-dry.txt"
PROV_DIFF="$(grep '^diff_hash: ' "$TMP/prov-dry.txt" | cut -d' ' -f2)"
"$ENXIO" trace append "$TMP/provenance.trace" --kind reconfigure --payload "$PROV_DIFF" > "$TMP/prov-append.txt"
grep -q '^seq: 1' "$TMP/prov-append.txt"
"$ENXIO" trace export "$TMP/provenance.trace" --json > "$TMP/prov-export.json"
grep -q "\"payload\":\"$PROV_DIFF\"" "$TMP/prov-export.json"
grep -q '"valid":true' "$TMP/prov-export.json"

echo "== capsule =="
"$ENXIO" capsule plan examples/capsule.json --check api.example.com | tee "$TMP/capsule-plan.txt"
grep -q "check api.example.com: ALLOW" "$TMP/capsule-plan.txt"
"$ENXIO" capsule plan examples/capsule.json --check evil.example.com > "$TMP/capsule-deny.txt"
grep -q "check evil.example.com: DENY" "$TMP/capsule-deny.txt"
"$ENXIO" capsule plan examples/capsule.json --check-port 443 > "$TMP/capsule-port-allow.txt"
grep -q "check-port 443: ALLOW" "$TMP/capsule-port-allow.txt"
"$ENXIO" capsule plan examples/capsule.json --check-port 80 > "$TMP/capsule-port-deny.txt"
grep -q "check-port 80: DENY" "$TMP/capsule-port-deny.txt"
echo "== capsule plan --json (v0.26.0) =="
"$ENXIO" capsule plan examples/capsule.json --json > "$TMP/capsule-plan1.json"
"$ENXIO" capsule plan examples/capsule.json --json > "$TMP/capsule-plan2.json"
diff -u "$TMP/capsule-plan1.json" "$TMP/capsule-plan2.json"
grep -q '"network_default":"deny"' "$TMP/capsule-plan1.json"
grep -q '"claim_class":"SIMULATION"' "$TMP/capsule-plan1.json"
grep -q '"fingerprint":"051fadd599e12b4a"' "$TMP/capsule-plan1.json"
grep -q '"isolation":"directory+policy' "$TMP/capsule-plan1.json"
grep -q '"policy_hash"' "$TMP/capsule-plan1.json"
"$ENXIO" capsule plan examples/capsule.json --check api.example.com --check evil.example.com --check-port 443 --check-port 80 --json > "$TMP/capsule-plan-checks.json"
grep -q '"allowed":true,"target":"host:api.example.com"' "$TMP/capsule-plan-checks.json"
grep -q '"allowed":false,"target":"host:evil.example.com"' "$TMP/capsule-plan-checks.json"
grep -q '"allowed":true,"target":"port:443"' "$TMP/capsule-plan-checks.json"
grep -q '"allowed":false,"target":"port:80"' "$TMP/capsule-plan-checks.json"
if diff -q "$TMP/capsule-plan1.json" "$TMP/capsule-plan-checks.json" >/dev/null; then
  echo "capsule plan with checks must hash differently" >&2; exit 1
fi
"$ENXIO" capsule plan examples/capsule.json --check api.example.com > "$TMP/capsule-plan-human.txt"
grep -q '^policy_hash: ' "$TMP/capsule-plan-human.txt"
if "$ENXIO" capsule plan examples/capsule.json --check-port 0 >/dev/null 2>&1; then
  echo "capsule plan --check-port 0 must fail" >&2; exit 1
fi
"$ENXIO" capsule materialize examples/capsule.json --root "$TMP/caps"
AUDIT="$(find "$TMP/caps" -name audit.trace | head -1)"
"$ENXIO" trace verify "$AUDIT"

echo "== capsule verify (v0.19.0) =="
CAPDIR="$(dirname "$AUDIT")"
"$ENXIO" capsule verify "$CAPDIR" | tee "$TMP/capsule-verify.txt"
grep -q '^CAPSULE VERIFY' "$TMP/capsule-verify.txt"
grep -q '^spec_id: router-sandbox' "$TMP/capsule-verify.txt"
grep -q '^fingerprint_ok: true' "$TMP/capsule-verify.txt"
grep -q '^network_default: deny' "$TMP/capsule-verify.txt"
grep -q '^work_dir: present' "$TMP/capsule-verify.txt"
grep -q '^audit: OK records=1 head=' "$TMP/capsule-verify.txt"
grep -q '^reality: SIMULATION' "$TMP/capsule-verify.txt"
grep -q '^capsule_hash: ' "$TMP/capsule-verify.txt"
"$ENXIO" capsule verify "$CAPDIR" --json > "$TMP/capsule-verify1.json"
"$ENXIO" capsule verify "$CAPDIR" --json > "$TMP/capsule-verify2.json"
diff -u "$TMP/capsule-verify1.json" "$TMP/capsule-verify2.json"
grep -q '"fingerprint_ok":true' "$TMP/capsule-verify1.json"
grep -q '"network_default":"deny"' "$TMP/capsule-verify1.json"
grep -q '"capsule_hash"' "$TMP/capsule-verify1.json"
cp -r "$CAPDIR" "$TMP/capsule-tampered"
sed -i 's/"network_default":"deny"/"network_default":"allow"/' "$TMP/capsule-tampered/policy.json"
if "$ENXIO" capsule verify "$TMP/capsule-tampered" > "$TMP/capsule-bad-policy.txt" 2>&1; then
  echo "capsule verify with tampered policy must fail" >&2; exit 1
fi
grep -q "network_default must be deny" "$TMP/capsule-bad-policy.txt"
cp -r "$CAPDIR" "$TMP/capsule-tampered-trace"
sed -i 's/"materialize"/"tampered"/' "$TMP/capsule-tampered-trace/audit.trace"
if "$ENXIO" capsule verify "$TMP/capsule-tampered-trace" > "$TMP/capsule-bad-trace.txt" 2>&1; then
  echo "capsule verify with tampered audit trace must fail" >&2; exit 1
fi
if "$ENXIO" capsule verify >/dev/null 2>&1; then
  echo "capsule verify without a dir must fail" >&2; exit 1
fi
if "$ENXIO" capsule verify "$TMP/no-such-capsule" >/dev/null 2>&1; then
  echo "capsule verify on missing dir must fail" >&2; exit 1
fi

echo "== capsule run (v0.28.0) =="
export ENXIO_SECRET_SENTINEL=do-not-pass
"$ENXIO" capsule run "$CAPDIR" -- sh -c 'echo ok > run-marker.txt; env > run-env.txt' > "$TMP/capsule-run.txt"
grep -q '^CAPSULE RUN' "$TMP/capsule-run.txt"
grep -q '^id: router-sandbox' "$TMP/capsule-run.txt"
grep -q '^env: scrubbed' "$TMP/capsule-run.txt"
grep -q '^isolation: directory+policy' "$TMP/capsule-run.txt"
grep -q '^network_isolation: none' "$TMP/capsule-run.txt"
grep -q '^exit_code: 0' "$TMP/capsule-run.txt"
grep -q '^audit: OK records=3 head=' "$TMP/capsule-run.txt"
grep -q '^reality: LOCAL EXECUTION' "$TMP/capsule-run.txt"
test -f "$CAPDIR/work/run-marker.txt"
grep -q 'ENXIO_CAPSULE=router-sandbox' "$CAPDIR/work/run-env.txt"
grep -q 'ENXIO_CAPSULE_FINGERPRINT=' "$CAPDIR/work/run-env.txt"
if grep -q 'ENXIO_SECRET_SENTINEL' "$CAPDIR/work/run-env.txt"; then
  echo "capsule run must scrub inherited env" >&2; exit 1
fi
unset ENXIO_SECRET_SENTINEL
"$ENXIO" capsule verify "$CAPDIR" > "$TMP/capsule-verify-after-run.txt"
grep -q '^audit: OK records=3 head=' "$TMP/capsule-verify-after-run.txt"
"$ENXIO" trace verify "$CAPDIR/audit.trace" > "$TMP/capsule-run-trace.txt"
grep -q '^records: 3' "$TMP/capsule-run-trace.txt"
set +e
"$ENXIO" capsule run "$CAPDIR" -- sh -c 'exit 3' > "$TMP/capsule-run-exit3.txt" 2>&1
RC=$?
set -e
if [ "$RC" -ne 3 ]; then
  echo "capsule run must pass through child exit code 3 (got $RC)" >&2; exit 1
fi
grep -q '^exit_code: 3' "$TMP/capsule-run-exit3.txt"
grep -q '^audit: OK records=5 head=' "$TMP/capsule-run-exit3.txt"
set +e
"$ENXIO" capsule run "$CAPDIR" >/dev/null 2>&1
RC=$?
set -e
if [ "$RC" -ne 2 ]; then
  echo "capsule run without -- must exit 2 (got $RC)" >&2; exit 1
fi
if "$ENXIO" capsule run "$CAPDIR" -- >/dev/null 2>&1; then
  echo "capsule run without a command must fail" >&2; exit 1
fi
if "$ENXIO" capsule run -- sh -c true >/dev/null 2>&1; then
  echo "capsule run without a capsule dir must fail" >&2; exit 1
fi
if "$ENXIO" capsule run "$TMP/no-such-capsule" -- sh -c true >/dev/null 2>&1; then
  echo "capsule run on missing dir must fail" >&2; exit 1
fi
echo "== capsule capabilities (v0.32.0) =="
"$ENXIO" capsule capabilities > "$TMP/caps.txt"
grep -q '^CAPSULE CAPABILITIES' "$TMP/caps.txt"
grep -q '^os: ' "$TMP/caps.txt"
grep -q '^env_scrub: available' "$TMP/caps.txt"
grep -q '^cgroups: not implemented' "$TMP/caps.txt"
grep -q '^mount_pid_namespaces: not implemented' "$TMP/caps.txt"
grep -q '^windows_job_objects: not implemented' "$TMP/caps.txt"
grep -q '^reality: CAPABILITY PROBE' "$TMP/caps.txt"
grep -q '^capabilities_hash: ' "$TMP/caps.txt"
"$ENXIO" capsule capabilities --json > "$TMP/caps1.json"
"$ENXIO" capsule capabilities --json > "$TMP/caps2.json"
diff -u "$TMP/caps1.json" "$TMP/caps2.json"
grep -q '"env_scrub":true' "$TMP/caps1.json"
grep -q '"cgroups":false' "$TMP/caps1.json"
grep -q '"mount_pid_namespaces":false' "$TMP/caps1.json"
grep -q '"windows_job_objects":false' "$TMP/caps1.json"
grep -q '"capabilities_hash"' "$TMP/caps1.json"
if unshare -rn -- true >/dev/null 2>&1; then
  grep -q '"net_none_available":true' "$TMP/caps1.json"
  grep -q '^net_none: available (unshare -rn probe OK)' "$TMP/caps.txt"
else
  grep -q '"net_none_available":false' "$TMP/caps1.json"
fi

echo "== capsule run --net-none (v0.31.0) =="
if unshare -rn -- true >/dev/null 2>&1; then
  "$ENXIO" capsule run --net-none "$CAPDIR" -- sh -c 'echo net > net-marker.txt' > "$TMP/capsule-run-net.txt"
  grep -q '^CAPSULE RUN' "$TMP/capsule-run-net.txt"
  grep -q '^isolation: directory+policy + user+net namespace' "$TMP/capsule-run-net.txt"
  grep -q '^network_isolation: linux user+net namespace via unshare -rn' "$TMP/capsule-run-net.txt"
  grep -q '^exit_code: 0' "$TMP/capsule-run-net.txt"
  grep -q '^audit: OK records=7 head=' "$TMP/capsule-run-net.txt"
  grep -q '^reality: LOCAL EXECUTION (directory+scrubbed env; user+net namespace' "$TMP/capsule-run-net.txt"
  test -f "$CAPDIR/work/net-marker.txt"
  "$ENXIO" trace verify "$CAPDIR/audit.trace" > "$TMP/capsule-run-net-trace.txt"
  grep -q '^records: 7' "$TMP/capsule-run-net-trace.txt"
  grep -q 'isolation=net=none' "$CAPDIR/audit.trace"
else
  echo "unshare -rn unavailable; checking honest failure"
  if "$ENXIO" capsule run --net-none "$CAPDIR" -- sh -c true > "$TMP/capsule-run-net.txt" 2>&1; then
    echo "capsule run --net-none must fail when user namespaces are unavailable" >&2; exit 1
  fi
  grep -qE "network namespace unavailable|only supported on Linux" "$TMP/capsule-run-net.txt"
fi
if "$ENXIO" capsule run "$CAPDIR" --bogus -- sh -c true >/dev/null 2>&1; then
  echo "capsule run with unknown flag must fail" >&2; exit 1
fi
cp -r "$CAPDIR" "$TMP/capsule-tampered-run"
sed -i 's/"exec-exit"/"tampered"/' "$TMP/capsule-tampered-run/audit.trace"
if "$ENXIO" capsule run "$TMP/capsule-tampered-run" -- sh -c true >/dev/null 2>&1; then
  echo "capsule run on tampered capsule must fail" >&2; exit 1
fi

echo "== audit report (v0.12.0) =="
"$ENXIO" audit examples/spec-100tb.json examples/router-inventory.json | tee "$TMP/audit.txt"
grep -q '^AUDIT REPORT' "$TMP/audit.txt"
grep -q '^spec_hash: ' "$TMP/audit.txt"
grep -q '^fleet_hash: ' "$TMP/audit.txt"
grep -q '^inventory: 2 nodes (active=1 idle=1 retired=0) opt_in=2' "$TMP/audit.txt"
grep -q '^attestation: 358772906698b5aa535285042a551fc210d57209a03639175696a9909ffc2df3' "$TMP/audit.txt"
grep -q '^trace: absent' "$TMP/audit.txt"
grep -q '^reality: SIMULATION' "$TMP/audit.txt"
grep -q '^audit_hash: ' "$TMP/audit.txt"
"$ENXIO" audit examples/spec-100tb.json examples/router-inventory.json --json > "$TMP/audit1.json"
"$ENXIO" audit examples/spec-100tb.json examples/router-inventory.json --json > "$TMP/audit2.json"
diff -u "$TMP/audit1.json" "$TMP/audit2.json"
grep -q '"audit_hash"' "$TMP/audit1.json"
grep -q '"inventory_attestation":"358772906698b5aa535285042a551fc210d57209a03639175696a9909ffc2df3"' "$TMP/audit1.json"
grep -q '"reality":"SIMULATION"' "$TMP/audit1.json"
"$ENXIO" trace append "$TMP/audit.trace" --kind audit --payload one >/dev/null
"$ENXIO" trace append "$TMP/audit.trace" --kind audit --payload two >/dev/null
"$ENXIO" trace append "$TMP/audit.trace" --kind audit --payload three >/dev/null
"$ENXIO" audit examples/spec-100tb.json examples/router-inventory.json --trace "$TMP/audit.trace" --json > "$TMP/audit-trace.json"
grep -q '"trace_valid":true' "$TMP/audit-trace.json"
grep -q '"trace_records":3' "$TMP/audit-trace.json"
grep -q '"trace_present":true' "$TMP/audit-trace.json"
if "$ENXIO" audit examples/spec-100tb.json examples/router-inventory.json --trace "$TMP/tampered.trace" >/dev/null 2>&1; then
  echo "audit with tampered trace must fail" >&2; exit 1
fi

echo "== audit --state-dir (v0.13.0) =="
mkdir -p "$TMP/audit-state"
cp examples/spec-100tb.json "$TMP/audit-state/spec.json"
cp examples/router-inventory.json "$TMP/audit-state/inventory.json"
"$ENXIO" audit --state-dir "$TMP/audit-state" | tee "$TMP/audit-state.txt"
grep -q '^AUDIT REPORT' "$TMP/audit-state.txt"
grep -q '^state_dir: ' "$TMP/audit-state.txt"
grep -q '^trace: absent' "$TMP/audit-state.txt"
"$ENXIO" audit --state-dir "$TMP/audit-state" --json > "$TMP/audit-state1.json"
diff -u "$TMP/audit1.json" "$TMP/audit-state1.json"
cp "$TMP/audit.trace" "$TMP/audit-state/daemon.trace"
"$ENXIO" audit --state-dir "$TMP/audit-state" | tee "$TMP/audit-state-trace.txt"
grep -q '^trace: OK records=3 head=' "$TMP/audit-state-trace.txt"
"$ENXIO" audit --state-dir "$TMP/audit-state" --json > "$TMP/audit-state2.json"
diff -u "$TMP/audit-trace.json" "$TMP/audit-state2.json"
if "$ENXIO" audit --state-dir "$TMP/audit-state" examples/spec-100tb.json >/dev/null 2>&1; then
  echo "audit with both --state-dir and positional paths must fail" >&2; exit 1
fi
if "$ENXIO" audit --state-dir "$TMP/no-such-state" >/dev/null 2>&1; then
  echo "audit with missing state dir must fail" >&2; exit 1
fi
cp "$TMP/audit-state/daemon.trace" "$TMP/audit-state/tampered.trace"
sed -i 's/"one"/"ONE"/' "$TMP/audit-state/tampered.trace"
if "$ENXIO" audit --state-dir "$TMP/audit-state" --trace "$TMP/audit-state/tampered.trace" >/dev/null 2>&1; then
  echo "audit --state-dir with tampered --trace must fail" >&2; exit 1
fi

echo "== vault refs (v0.18.0) =="
"$ENXIO" vault refs examples/router-inventory.json | tee "$TMP/vault-refs.txt"
grep -q '^VAULT REFS' "$TMP/vault-refs.txt"
grep -q '^files: 1' "$TMP/vault-refs.txt"
grep -q '^refs: 2' "$TMP/vault-refs.txt"
grep -q '^ref: vault:eu-1 uses=1' "$TMP/vault-refs.txt"
grep -q '^ref: vault:sg-1 uses=1' "$TMP/vault-refs.txt"
grep -q '^reality: REFERENCE CHECK' "$TMP/vault-refs.txt"
grep -q '^refs_hash: ' "$TMP/vault-refs.txt"
"$ENXIO" vault refs examples/router-inventory.json examples/router-inventory-extra.json | tee "$TMP/vault-refs-merge.txt"
grep -q '^files: 2' "$TMP/vault-refs-merge.txt"
"$ENXIO" vault refs examples/router-inventory.json examples/router-inventory-extra.json --json > "$TMP/vault-refs1.json"
"$ENXIO" vault refs examples/router-inventory.json examples/router-inventory-extra.json --json > "$TMP/vault-refs2.json"
diff -u "$TMP/vault-refs1.json" "$TMP/vault-refs2.json"
grep -q '"refs_hash"' "$TMP/vault-refs1.json"
grep -q '"refs_count":' "$TMP/vault-refs1.json"
grep -q '"name":"vault:sg-1"' "$TMP/vault-refs1.json"
grep -q '"reality":"REFERENCE CHECK' "$TMP/vault-refs1.json"
cat > "$TMP/bad-vault-ref.json" <<'JSON'
{"auth_ref":"vault:Bad Name!","inline":"topsecret"}
JSON
if "$ENXIO" vault refs "$TMP/bad-vault-ref.json" > "$TMP/vault-bad-out.txt" 2>&1; then
  echo "malformed vault reference must fail" >&2; exit 1
fi
if grep -q "Bad Name" "$TMP/vault-bad-out.txt"; then
  echo "vault error must not echo the malformed value" >&2; exit 1
fi
if grep -q "topsecret" "$TMP/vault-refs.txt" "$TMP/vault-refs1.json" "$TMP/vault-bad-out.txt"; then
  echo "vault refs must never print non-vault values" >&2; exit 1
fi
if "$ENXIO" vault refs >/dev/null 2>&1; then
  echo "vault refs without files must fail" >&2; exit 1
fi

echo "== vault init + check (v0.22.0) =="
VAULT_DIR="$TMP/vault-ops"
mkdir -p "$VAULT_DIR"
"$ENXIO" vault init "$VAULT_DIR/vault.json" | tee "$TMP/vault-init.txt"
grep -q '^VAULT INITIALIZED' "$TMP/vault-init.txt"
grep -q '^version: 1' "$TMP/vault-init.txt"
grep -q '^entries: 0' "$TMP/vault-init.txt"
if "$ENXIO" vault init "$VAULT_DIR/vault.json" >/dev/null 2>&1; then
  echo "vault init must refuse to overwrite an existing vault" >&2; exit 1
fi
if [ "$(uname -s)" = "Linux" ] || [ "$(uname -s)" = "Darwin" ]; then
  [ "$(stat -c '%a' "$VAULT_DIR/vault.json" 2>/dev/null || stat -f '%Lp' "$VAULT_DIR/vault.json")" = "600" ] || { echo "vault init must create mode 0600" >&2; exit 1; }
fi
cat > "$VAULT_DIR/vault.json" <<'JSON'
{"secrets":{"eu-1":"s3cr3t-eu-value","sg-1":"s3cr3t-sg-value","unused-1":"unused-value"},"version":1}
JSON
chmod 600 "$VAULT_DIR/vault.json"
"$ENXIO" vault check "$VAULT_DIR/vault.json" examples/router-inventory.json | tee "$TMP/vault-check.txt"
grep -q '^VAULT CHECK' "$TMP/vault-check.txt"
grep -q '^required: 2' "$TMP/vault-check.txt"
grep -q '^present: 2' "$TMP/vault-check.txt"
grep -q '^missing: 0' "$TMP/vault-check.txt"
grep -q '^unused: 1' "$TMP/vault-check.txt"
grep -q '^reality: REFERENCE CHECK (vault values are never printed)' "$TMP/vault-check.txt"
grep -q '^check_hash: ' "$TMP/vault-check.txt"
"$ENXIO" vault check "$VAULT_DIR/vault.json" examples/router-inventory.json --json > "$TMP/vault-check1.json"
"$ENXIO" vault check "$VAULT_DIR/vault.json" examples/router-inventory.json --json > "$TMP/vault-check2.json"
diff -u "$TMP/vault-check1.json" "$TMP/vault-check2.json"
grep -q '"required":2' "$TMP/vault-check1.json"
grep -q '"present":2' "$TMP/vault-check1.json"
grep -q '"missing":0' "$TMP/vault-check1.json"
grep -q '"unused":1' "$TMP/vault-check1.json"
grep -q '"check_hash"' "$TMP/vault-check1.json"
if grep -q "s3cr3t" "$TMP/vault-check.txt" "$TMP/vault-check1.json" "$TMP/vault-init.txt"; then
  echo "vault check must never print secret values" >&2; exit 1
fi
cat > "$VAULT_DIR/vault-missing.json" <<'JSON'
{"secrets":{"eu-1":"s3cr3t-eu-value"},"version":1}
JSON
chmod 600 "$VAULT_DIR/vault-missing.json"
if "$ENXIO" vault check "$VAULT_DIR/vault-missing.json" examples/router-inventory.json > "$TMP/vault-missing-out.txt" 2>&1; then
  echo "vault check with missing handle must fail" >&2; exit 1
fi
grep -q 'MISSING: vault:sg-1' "$TMP/vault-missing-out.txt"
if grep -q "s3cr3t" "$TMP/vault-missing-out.txt"; then
  echo "vault check errors must never print secret values" >&2; exit 1
fi
if [ "$(uname -s)" = "Linux" ] || [ "$(uname -s)" = "Darwin" ]; then
  cp "$VAULT_DIR/vault.json" "$VAULT_DIR/vault-open.json"
  chmod 644 "$VAULT_DIR/vault-open.json"
  if "$ENXIO" vault check "$VAULT_DIR/vault-open.json" examples/router-inventory.json > "$TMP/vault-open-out.txt" 2>&1; then
    echo "vault check with too-open permissions must fail" >&2; exit 1
  fi
  grep -q 'permissions too open' "$TMP/vault-open-out.txt"
fi
if "$ENXIO" vault check "$VAULT_DIR/vault.json" >/dev/null 2>&1; then
  echo "vault check without manifests must fail" >&2; exit 1
fi

echo "== bench (Q19) =="
"$ENXIO" bench --count 120 --json > "$TMP/bench.json"
grep -q '"deterministic":true' "$TMP/bench.json"
grep -q '"specs":120' "$TMP/bench.json"
grep -q '"plan_steps":96' "$TMP/bench.json"

echo "== daemon + app =="
"$SERVERD" --state-dir "$TMP/state" --ticks 3 --interval-ms 0
"$ENXIO" daemon status --state-dir "$TMP/state" | tee "$TMP/daemon-status.txt"
grep -q "trace: OK records=3" "$TMP/daemon-status.txt"
"$ENXIO" trace verify "$TMP/state/daemon.trace"
"$ENXIO" trace export "$TMP/state/daemon.trace" --json > "$TMP/trace-export.json"
grep -q '"records_count":3' "$TMP/trace-export.json"
grep -q '"valid":true' "$TMP/trace-export.json"
"$ENXIO" trace export "$TMP/state/daemon.trace" | tee "$TMP/trace-export.txt"
grep -q '^TRACE EXPORT' "$TMP/trace-export.txt"
grep -q '^valid: true' "$TMP/trace-export.txt"
"$ENXIO" trace append "$TMP/manual.trace" --kind review --payload 'pr=1' | tee "$TMP/trace-append.txt"
grep -q '^seq: 1' "$TMP/trace-append.txt"
"$ENXIO" trace append "$TMP/manual.trace" --kind tick --payload '{"n":2}' >/dev/null
"$ENXIO" trace verify "$TMP/manual.trace" | tee "$TMP/manual-verify.txt"
grep -q '^records: 2' "$TMP/manual-verify.txt"
cp "$TMP/manual.trace" "$TMP/tampered.trace"
sed -i 's/pr=1/pr=9/' "$TMP/tampered.trace"
if "$ENXIO" trace append "$TMP/tampered.trace" --kind x --payload y >/dev/null 2>&1; then
  echo "expected tampered trace append to fail"; exit 1
fi
if "$ENXIO" trace export "$TMP/tampered.trace" >/dev/null 2>&1; then
  echo "expected tampered trace export to report invalid"; exit 1
fi
"$APP" --once --state-dir "$TMP/state" > "$TMP/app1.txt"
"$APP" --once --state-dir "$TMP/state" > "$TMP/app2.txt"
diff -u "$TMP/app1.txt" "$TMP/app2.txt"
grep -q "Exodus Router" "$TMP/app1.txt"
grep -q "Engineered VPS" "$TMP/app1.txt"
cp examples/spec-small.json "$TMP/state/spec.json"
cp examples/router-inventory.json "$TMP/state/inventory.json"
"$APP" --once --page fleet --state-dir "$TMP/state" | tee "$TMP/app-fleet.txt"
grep -q "ENXIO-SERVER - fleet view" "$TMP/app-fleet.txt"
grep -q "claim=SIMULATION" "$TMP/app-fleet.txt"
grep -q "inventory: 2 nodes (active=1 idle=1 retired=0)" "$TMP/app-fleet.txt"
grep -q "reality  : SIMULATION" "$TMP/app-fleet.txt"
"$APP" --once --page help --state-dir "$TMP/state" | tee "$TMP/app-help.txt"
grep -q "ENXIO-SERVER - help & about" "$TMP/app-help.txt"
grep -q "Jump : O overview | F fleet | A audit | H help" "$TMP/app-help.txt"

echo "== app audit view (v0.13.1) =="
"$APP" --once --page audit --state-dir "$TMP/state" | tee "$TMP/app-audit.txt"
grep -q "ENXIO-SERVER - audit view" "$TMP/app-audit.txt"
grep -q "claim=SIMULATION" "$TMP/app-audit.txt"
grep -q "inventory: 2 nodes (active=1 idle=1 retired=0) opt_in=2" "$TMP/app-audit.txt"
grep -q "trace    : OK records=3 head=" "$TMP/app-audit.txt"
grep -q "reality  : SIMULATION" "$TMP/app-audit.txt"
"$ENXIO" audit --state-dir "$TMP/state" --json > "$TMP/audit-app-state.json"
CLI_HASH="$(sed -n 's/.*"audit_hash":"\([0-9a-f]*\)".*/\1/p' "$TMP/audit-app-state.json")"
APP_HASH="$(awk '/^audit    : /{print $3}' "$TMP/app-audit.txt")"
[ -n "$CLI_HASH" ] && [ "$CLI_HASH" = "$APP_HASH" ] || { echo "app audit_hash ($APP_HASH) != cli audit_hash ($CLI_HASH)" >&2; exit 1; }
grep -q "^audit    : $CLI_HASH$" "$TMP/app-audit.txt"

echo "== doctor (v0.24.0) =="
"$ENXIO" doctor --state-dir "$TMP/state" | tee "$TMP/doctor.txt"
grep -q '^ENXIO DOCTOR' "$TMP/doctor.txt"
grep -q '^state_dir: ' "$TMP/doctor.txt"
grep -q '^ok: daemon (status=ok tick=3)' "$TMP/doctor.txt"
grep -q '^ok: spec (enxio-edge-4gb' "$TMP/doctor.txt"
grep -q '^ok: inventory (2 nodes opt_in=2)' "$TMP/doctor.txt"
grep -q '^ok: trace (OK records=3 head=' "$TMP/doctor.txt"
grep -q "^ok: audit (audit_hash=$CLI_HASH)" "$TMP/doctor.txt"
grep -q '^summary: ok=5 warn=0 fail=0' "$TMP/doctor.txt"
grep -q '^reality: DIAGNOSTIC (read-only; no network, no secrets)' "$TMP/doctor.txt"
grep -q '^doctor_hash: ' "$TMP/doctor.txt"
"$ENXIO" doctor --state-dir "$TMP/state" --json > "$TMP/doctor1.json"
"$ENXIO" doctor --state-dir "$TMP/state" --json > "$TMP/doctor2.json"
diff -u "$TMP/doctor1.json" "$TMP/doctor2.json"
grep -q '"fails":0' "$TMP/doctor1.json"
grep -q '"ok":5' "$TMP/doctor1.json"
grep -q '"warns":0' "$TMP/doctor1.json"
grep -q '"name":"audit"' "$TMP/doctor1.json"
grep -q '"doctor_hash"' "$TMP/doctor1.json"
mkdir -p "$TMP/empty-state"
"$ENXIO" doctor --state-dir "$TMP/empty-state" | tee "$TMP/doctor-empty.txt"
grep -q '^warn: daemon (' "$TMP/doctor-empty.txt"
grep -q '^warn: spec (' "$TMP/doctor-empty.txt"
grep -q '^warn: inventory (' "$TMP/doctor-empty.txt"
grep -q '^warn: trace (' "$TMP/doctor-empty.txt"
grep -q '^summary: ok=0 warn=5 fail=0' "$TMP/doctor-empty.txt"
cp -r "$TMP/state" "$TMP/state-bad"
sed -i 's/"tick"/"tock"/' "$TMP/state-bad/daemon.trace"
if "$ENXIO" doctor --state-dir "$TMP/state-bad" > "$TMP/doctor-bad.txt" 2>&1; then
  echo "doctor on tampered state dir must fail" >&2; exit 1
fi
grep -q '^fail: trace (' "$TMP/doctor-bad.txt"
grep -q '^warn: audit (skipped' "$TMP/doctor-bad.txt"
grep -q '^summary: ok=3 warn=1 fail=1' "$TMP/doctor-bad.txt"
if "$ENXIO" doctor --state-dir "$TMP/no-such-state" >/dev/null 2>&1; then
  echo "doctor on missing state dir must fail" >&2; exit 1
fi
if "$ENXIO" doctor --state-dir >/dev/null 2>&1; then
  echo "doctor --state-dir without value must fail" >&2; exit 1
fi

echo "== version manager =="
VHOME="$TMP/vm-home"
mkdir -p "$VHOME/data"
echo '{"keep":true}' > "$VHOME/data/user.json"
SRC1="$TMP/src-0.9.0"
mkdir -p "$SRC1"
cp "$ENXIO" "$SERVERD" "$APP" "$LAUNCHER" "$SRC1/"
echo "0.9.0" > "$SRC1/VERSION"
"$ENXIO" vm install "$SRC1" --home "$VHOME" | tee "$TMP/vm-install.txt"
grep -q "INSTALLED version=0.9.0" "$TMP/vm-install.txt"
"$ENXIO" vm current --home "$VHOME" | grep -q "0.9.0"
"$ENXIO" vm list --home "$VHOME" | grep -q "0.9.0"
"$LAUNCHER" list --home "$VHOME" | grep -q "0.9.0"
SRC2="$TMP/src-0.9.0b"
cp -r "$SRC1" "$SRC2"
echo "reinstalled" >> "$SRC2/enxio"
"$ENXIO" vm reinstall 0.9.0 --from "$SRC2" --home "$VHOME" | grep -q "data_preserved=true"
grep -q '"keep":true' "$VHOME/data/user.json"
if "$ENXIO" vm remove 0.9.0 --home "$VHOME" >/dev/null 2>&1; then
  echo "removing active version must fail" >&2; exit 1
fi
"$ENXIO" vm data --home "$VHOME" | grep -q "files=1"
ENXIO_HOME="$VHOME" "$LAUNCHER" launch app --once | grep -q "ENXIO-SERVER"
ENXIO_HOME="$VHOME" "$LAUNCHER" verify | grep -q "VERIFY OK version=0.9.0"
echo tampered >> "$VHOME/versions/0.9.0/enxio"
if "$ENXIO" vm verify 0.9.0 --home "$VHOME" >/dev/null 2>&1; then
  echo "tampered installed binary must fail vm verify" >&2; exit 1
fi
if ENXIO_HOME="$VHOME" "$LAUNCHER" launch app --once >/dev/null 2>&1; then
  echo "launcher must refuse tampered version" >&2; exit 1
fi
grep -q '"keep":true' "$VHOME/data/user.json"

echo "== README visual docs =="
for asset in docs/assets/visions-architecture.gif docs/assets/visions-architecture.svg docs/assets/screenshot-cli.png docs/assets/screenshot-dashboard.png docs/assets/screenshot-gui.png docs/assets/screenshot-gui-light.png docs/assets/screenshot-gui-fleet.png docs/assets/cli-demo.webm docs/assets/cli-demo.mp4 docs/assets/cli-demo-poster.png; do
  [ -s "$asset" ] || { echo "missing visual asset: $asset" >&2; exit 1; }
done
grep -q "docs/assets/visions-architecture.gif" README.md
grep -q "docs/assets/screenshot-cli.png" README.md
grep -q "docs/assets/screenshot-dashboard.png" README.md
grep -q "docs/assets/screenshot-gui.png" README.md
grep -q "docs/assets/screenshot-gui-light.png" README.md
grep -q "docs/assets/screenshot-gui-fleet.png" README.md
grep -q "docs/assets/cli-demo.webm" README.md
gif_bytes=$(wc -c < docs/assets/visions-architecture.gif)
[ "$gif_bytes" -le 5242880 ] || { echo "GIF exceeds 5 MB: $gif_bytes" >&2; exit 1; }
echo "visual assets OK (gif ${gif_bytes} bytes)"

echo "== desktop GUI + icons =="
for icon in assets/icons/enxio.ico assets/icons/enxio-32.png assets/icons/enxio-256.png assets/icons/enxio-512.png packaging/enxio-app.desktop scripts/install-desktop.sh; do
  [ -s "$icon" ] || { echo "missing desktop asset: $icon" >&2; exit 1; }
done
if command -v xvfb-run >/dev/null 2>&1; then
  GUI_OUT="$(xvfb-run -a "$APP" --gui --gui-exit-after-ms 2000 --state-dir "$TMP/state")"
  echo "$GUI_OUT"
  echo "$GUI_OUT" | grep -q "gui window created"
  GUI_LIGHT="$(xvfb-run -a "$APP" --gui --theme light --font-scale 2 --page help --gui-exit-after-ms 1500 --state-dir "$TMP/state")"
  echo "$GUI_LIGHT"
  echo "$GUI_LIGHT" | grep -q "theme=light font_scale=2 page=help"
else
  echo "xvfb-run not available; skipping GUI smoke"
fi
set +e
DISPLAY= WAYLAND_DISPLAY= "$APP" --gui --gui-exit-after-ms 100 > "$TMP/gui-err-out.txt" 2> "$TMP/gui-err.txt"
GUI_ERR_RC=$?
set -e
[ "$GUI_ERR_RC" -eq 1 ] || { echo "GUI without display should exit 1 (got $GUI_ERR_RC)" >&2; exit 1; }
grep -q "DISPLAY is not set" "$TMP/gui-err.txt"

echo "== quality & domain docs =="
for doc in docs/QUALITY.md docs/INSIGHTS-VPS.md .gitattributes; do
  [ -s "$doc" ] || { echo "missing doc: $doc" >&2; exit 1; }
done
grep -q "Q6" docs/QUALITY.md
grep -q "https://github.com/wnstify/rostr" docs/INSIGHTS-VPS.md
git ls-files --eol README.md | grep -q "i/lf" || { echo "README must be LF in repo" >&2; exit 1; }

echo "VERIFY OK"
