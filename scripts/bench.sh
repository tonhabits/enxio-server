#!/usr/bin/env bash
# Q19: deterministic large-fleet benchmark (100+ specs and router nodes) for CI.
# Usage: bash scripts/bench.sh [path-to-enxio]
set -euo pipefail

ENXIO="${1:-target/debug/enxio}"
if [ ! -x "$ENXIO" ] && [ -x "target/debug/enxio.exe" ]; then
  ENXIO="target/debug/enxio.exe"
fi
COUNT="${BENCH_COUNT:-120}"
MAX_MS="${BENCH_MAX_MS:-3000}"

OUT1="$("$ENXIO" bench --count "$COUNT" --json)"
OUT2="$("$ENXIO" bench --count "$COUNT" --json)"
echo "$OUT1"

python3 - "$OUT1" "$OUT2" "$COUNT" "$MAX_MS" <<'PY'
import json, sys
a, b, count, max_ms = json.loads(sys.argv[1]), json.loads(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
assert a["count"] == count and a["specs"] == count, a
assert a["deterministic"] is True and b["deterministic"] is True, (a, b)
assert a["fleet_hash"] == b["fleet_hash"], "fleet_hash differs between runs"
assert a["quota_hash"] == b["quota_hash"], "quota_hash differs between runs"
assert a["inventory_attestation"] == b["inventory_attestation"], "attestation differs between runs"
assert len(a["fleet_hash"]) == 64 and len(a["inventory_attestation"]) == 64
assert a["elapsed_ms"] <= max_ms, f"bench too slow: {a['elapsed_ms']} ms > {max_ms} ms"
print(f"BENCH OK count={count} elapsed_ms={a['elapsed_ms']}/{b['elapsed_ms']} fleet_hash={a['fleet_hash'][:12]} attestation={a['inventory_attestation'][:12]}")
PY
