# SECURITY — ENXIO-SERVER

## Hard security boundaries

ENXIO-SERVER is an inventory and orchestration tool for **authorized** infrastructure only.

- **Opt-in only.** Every router node must carry `consent.opt_in = true` with basis `owner` or
  `explicit-opt-in`. The validator rejects the entire inventory otherwise.
- **No scanning.** The codebase performs no port scanning, host discovery, or probing.
- **No unauthorized access.** No brute force, no credential reuse, no bypass of provider ToS.
- **Credentials by reference.** Manifests only hold `vault:<name>` handles. Secret material
  must never be written to manifests, traces, logs, or the repository.
- **Default deny.** Capsule network policy denies everything not explicitly allowlisted;
  the wildcard `*` is rejected at validation time.

## LTC (Local Trusted Core) hygiene

- Secrets stay in an external vault (operator-managed, file mode `0600`, outside the repo).
- Logs and proof traces contain event kinds and deterministic payloads only; never secrets.
- Capsule audit trails are hash-chained; any edit breaks verification.
- Daemon state lives under a local `--state-dir`; no telemetry, no outbound network calls.

## Threat model (v0.1.0)

| Threat | Mitigation | Status |
| --- | --- | --- |
| Unauthorized host added to inventory | Consent validation rejects non-opt-in nodes | Implemented, tested |
| Secret leaked into manifest | `vault:` reference format enforced; tests reject free-form secrets | Implemented, tested |
| Tampered audit/proof trace | SHA-256 hash chain verification | Implemented, tested |
| Capsule reaching unlisted host | Default-deny allowlist, wildcard `*` forbidden | Implemented, tested (policy level) |
| Malicious manifest input | Strict integer-only JSON parser, explicit validation errors | Implemented, tested |
| Kernel-level isolation escape | Namespace/cgroup enforcement | **Partial (opt-in)**: `capsule run --net-none` uses a Linux user+net namespace via `unshare -rn` (probed first, honest failure); cgroup/mount/pid isolation is **not** implemented |
| Supply chain | Zero external crate dependencies | Implemented |

## Honest disclosure

- v0.1.0 does **not** create Linux namespaces or cgroups. `enxio-capsule` materializes an
  isolated directory with policy files and an audit chain. Kernel-level isolation is planned
  and must be implemented and verified before it is claimed.
- v0.1.0 does **not** open network connections. Router connection plans are descriptive
  (`executed: false`). Live connectors will require explicit operator registration.
- `enxio capsule capabilities [--json]` (v0.32.0) probes the local machine honestly:
  directory+policy default class, env scrub available, whether `unshare -rn` actually works
  (`net_none_available` + detail), and explicit `not implemented` for cgroups,
  mount/PID namespaces, and Windows Job Objects.
- `enxio capsule run <capsule-dir> -- <command> [args...]` (v0.28.0) executes a local
  process with cwd = capsule `work/` and a scrubbed environment (inherited `PATH`,
  `HOME`/`TMPDIR`/`TEMP`/`TMP` = `work/`, `ENXIO_CAPSULE`, `ENXIO_CAPSULE_FINGERPRINT`;
  Windows also keeps `SystemRoot`/`ComSpec`/`PATHEXT`/`WINDIR`), after verifying capsule
  integrity and appending `exec-start`/`exec-exit` records to the hash-chained audit trace.
  It does **not** create kernel namespaces, cgroups, or network isolation: the default-deny
  policy is declarative and a default run prints `network_isolation: none` and
  `reality: LOCAL EXECUTION`. With `--net-none` (Linux only, opt-in) the command is wrapped
  in `unshare -rn --` after probing that user+net namespaces work; the run then prints
  `network_isolation: linux user+net namespace via unshare -rn (loopback only; other
  namespaces not isolated)` and records `isolation=net=none` in the audit `exec-start`
  payload. Cgroups, mount, and PID namespaces are still not isolated. Command arguments are
  never written to the audit payload (only the program basename, spec id, and fingerprint).
- The native GUI (`enxio-app`) uses `unsafe` only for OS FFI calls (X11 on Linux, Win32/GDI
  on Windows) with no network access; it never executes external commands.
- `enxio-launcher launch <app|cli|daemon>` spawns the selected binary directly from
  `<home>/versions/<active>/` via `std::process::Command` (no shell, fixed binary names);
  version installation copies files from an operator-supplied directory and records SHA-256
  hashes in `<home>/versions.json`; when the source ships `SHA256SUMS.txt` every entry is
  verified before copying, `enxio vm verify` recomputes installed hashes, and `launch`
  refuses to spawn a binary whose hash does not match the recorded value. User data under
  `<home>/data/` is never modified by version operations.

## Reporting

Open a private security advisory on GitHub or contact the maintainers directly. Do not include
credentials or live host details in public issues.
