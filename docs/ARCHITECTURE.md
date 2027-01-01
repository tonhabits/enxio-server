# ARCHITECTURE — ENXIO-SERVER

## Overview

ENXIO-SERVER is a zero-dependency Rust workspace. Every crate is deterministic and
network-free in v0.1.0.

```
                 ┌──────────────────────────────────────────────┐
                 │                 enxio-app                    │
                 │        terminal dashboard (--once)           │
                 └──────────────────────┬───────────────────────┘
                                        │ reads heartbeat.json / trace
┌───────────────────────────────────────▼───────────────────────────────────────┐
│                              enxio-daemon                                     │
│  bin enxio (CLI): selfcheck | spec | capsule | router | trace | daemon        │
│  bin enxio-serverd: tick loop -> heartbeat.json + daemon.trace                │
└───────┬───────────────────────────────┬───────────────────────────────┬───────┘
        │                               │                               │
┌───────▼────────┐            ┌─────────▼─────────┐          ┌──────────▼────────┐
│ enxio-router   │            │  enxio-capsule    │          │   enxio-core      │
│ inventory,     │            │ policy, allowlist,│          │ sha256, json,     │
│ consent,       │            │ materialize,      │          │ proof trace,      │
│ merge/split,   │            │ audit chain       │          │ spec engine       │
│ attestation    │            │                   │          │                   │
└────────────────┘            └───────────────────┘          └───────────────────┘
```

Dependency direction: `enxio-core` has no internal deps; `enxio-capsule` and `enxio-router`
depend on `enxio-core`; `enxio-daemon` depends on all three; `enxio-app` depends on
`enxio-core` only.

## enxio-core

- **sha256** — pure-Rust SHA-256 (FIPS 180-4) with standard test vectors.
- **json** — deterministic JSON value model (`BTreeMap` objects => sorted keys), strict
  parser (integers only, no floats), canonical serializer. Used for every manifest, trace
  line, and heartbeat.
- **trace** — `ProofTrace`: append-only records `{seq, kind, payload, prev, hash}` where
  `hash = SHA-256(canonical_json([seq, kind, payload, prev]))` and `prev` starts at
  `SHA-256("enxio-proof-trace-genesis-v1")`. `verify()` recomputes the full chain and detects
  any tamper or gap.
- **spec** — Engineered VPS spec:
  - `Capacity { disk_gb, ram_gb, vram_gb, nvme_gb }`, each capped at `TARGET_GB = 100_000`
    (100 TB decimal). `quota()` returns the capped capacity; `virtual_bytes()` converts with
    `gb * 1_000_000_000`.
  - `OsProfile`: `linux`, `macos`, `windows`, `custom:<name>`.
  - `PortSpec { name, mode: ingress|egress, port: 1..=65535, protocol: tcp|udp }`.
  - `VpsSpec::validate()`: name/port/label slugs, capacity cap, at least one capacity
    dimension > 0, duplicate port names, port endpoint conflicts (`mode/protocol/port`),
    label value rules; `spec_hash()`, `claim_class()` = `SIMULATION`.
  - CLI `--json` on `spec show`, `spec diff`, `spec quota` prints canonical JSON
    (sorted keys; hashes included) for review workflows.
  - `diff_specs(a, b)` -> `SpecDiff { from_hash, to_hash, changes, diff_hash }`: changes are
    emitted in fixed order (name, os, capacity.disk_gb/ram_gb/vram_gb/nvme_gb, ports sorted
    by name, labels sorted by key) with `before -> after` strings; `diff_hash` is SHA-256
    over canonical JSON of the diff. CLI: `enxio spec diff <from> <to>`.
  - `parse_specs(value)` accepts a single spec or a fleet manifest `{ "specs": [...] }`;
    `fleet_quota(specs)` -> `FleetQuota { spec_count, raw, quota, over_target, fleet_hash }`
    where raw sums each dimension (saturating), quota caps each dimension at `TARGET_GB`, and
    `fleet_hash` is SHA-256 over sorted spec hashes + raw/quota/over_target. CLI:
    `enxio spec quota <file> [<file> ...]`.

## enxio-capsule

- `CapsuleSpec`: id, host allowlist (exact host or `*.domain`; `*` forbidden), egress port
  allowlist, memory/disk limits in MB, CPU quota in permille (1..=1000).
- `fingerprint()` = first 16 hex chars of SHA-256 over canonical JSON.
- `network_allowed(host)` and `port_allowed(port)`: default deny; both are exposed via
  `enxio capsule plan <file> --check <host> --check-port <port>`.
- `materialize(spec, root)`: validates, creates `<root>/capsules/<fingerprint>/` with
  `policy.json`, `work/`, and `audit.trace`; appends a `materialize` event to the audit chain.
- Isolation in v0.1.0 is directory + policy + audit. Kernel namespace/cgroup enforcement is a
  documented next step; it must not be claimed as present until implemented and tested.

## enxio-router

- `Inventory { nodes: Vec<Node> }`; `Node` has id, host, port, user, `auth_ref` (`vault:...`),
  `Consent { opt_in, basis: owner|explicit-opt-in, recorded_at }`, tags, capacity, os, status
  (`active|idle|retired`).
- `validate()` rejects: duplicate ids, missing opt-in, non-owner basis, malformed `vault:`
  reference, invalid capacity/OS/ports, unknown status.
- Deterministic operations: `merge`, `split_by_tag`, `reconfigure(ops)` with ops
  `add | remove | retag | set_status | set_capacity`.
- `attestation()` = SHA-256 over canonical JSON of the id-sorted inventory.
- `health_report()` = deterministic score from manifest status, labeled `SIMULATION`.
- `connection_plan()` = ordered connection descriptors with `executed: false`; no sockets.

## enxio-daemon

- `enxio` CLI dispatches to the crates above and returns deterministic exit codes
  (`0` ok, `1` validation/verification failure, `2` usage error).
- `enxio vm` + `enxio-launcher` (module `vm`): version store `<home>/versions/<v>/`,
  index `versions.json`, `current`, user data `<home>/data/` (never touched). Commands:
  `list`, `install <dir> [--as <v>] [--force]`, `use <v>`, `reinstall <v> --from <dir>`,
  `remove <v>` (refuses active), `current`, `data`; `enxio-launcher launch <app|cli|daemon>`
  runs the active version binary directly (no shell).
- `enxio-serverd` tick loop: optional `inventory.json` and `spec.json` in `--state-dir` are
  hashed each tick; a heartbeat `{tick, inventory_hash, spec_hash, capsules, status,
  trace_head}` is written to `heartbeat.json` and a `tick` record appended to `daemon.trace`.
  Deterministic: no wall-clock fields. `--ticks N` runs N ticks and exits; `--ticks 0` runs
  until interrupted.

## enxio-app

- Terminal dashboard rendering daemon heartbeat, both vision summaries, and trace status.
- `--once` prints a single frame (used by smoke tests), `--version` prints the version,
  interactive mode refreshes on Enter and quits on `q`.

## Determinism & verification

- Same input => same hash across runs and platforms (no floats, sorted JSON keys, no locale).
- `scripts/verify.sh` runs workspace tests, builds binaries, executes selfcheck, CLI flows,
  and compares repeated outputs for byte equality.
- CI runs on Linux, Windows, and macOS; release workflow builds both Linux `.tar.gz` and
  Windows `.zip`, checksums them, and smoke-tests the archives.
