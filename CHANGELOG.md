# Changelog

All notable changes to ENXIO-SERVER are documented here. The format follows Keep a Changelog
and the project uses semantic versioning.

## [0.32.0] - 2027-01-02

### Added

- `enxio capsule capabilities [--json]`: honest local isolation capability probe
  (`enxio_capsule::probe_capabilities`). Reports `os`, default `isolation` class,
  `env_scrub` available, `net_none` availability with the real probe result
  (`available (unshare -rn probe OK)` or `unavailable: <reason>`), and explicitly marks
  `cgroups`, `mount_pid_namespaces`, and `windows_job_objects` as `not implemented`.
  Deterministic canonical JSON plus `capabilities_hash` (SHA-256 of the body), human
  output ends with `reality: CAPABILITY PROBE (local machine; no network, no secrets)`
  and `capabilities_hash: …`. The `--net-none` probe logic is shared with
  `capsule run` (`net_none_probe`).

## [0.31.0] - 2027-01-02

### Added

- `enxio capsule run <capsule-dir> [--net-none] -- <command> [args...]`: opt-in Linux
  network namespace via `unshare -rn` (`--net-none`). The capability is probed before
  anything runs: if `unshare` is missing, `unshare -rn` fails (unprivileged user namespaces
  disabled), or the OS is not Linux, the command fails with an actionable hint and no
  `exec-start` record is appended. On success the audit `exec-start` payload records
  `isolation=net=none`, output prints `network_isolation: linux user+net namespace via
  unshare -rn (loopback only; other namespaces not isolated)` and `isolation: directory+policy
  + user+net namespace (unshare -rn; no cgroup/mount/pid isolation)`, and the child exit code
  is still passed through. Default behavior (no flag) is unchanged: `network_isolation: none`.

## [0.30.0] - 2027-01-02

### Changed

- README CLI screenshot refreshed from the `v0.29.0` release archive
  (`docs/assets/screenshot-cli.png`, 1460x1414, ~207 KB): `selfcheck`, `spec validate`
  fleet manifest, `capsule run` (scrubbed env + `exec-start`/`exec-exit` audit records),
  `capsule verify`, `router simulate`, and `doctor --state-dir`. Temp paths normalized to
  `/tmp/`; alt text and caption updated to match the image and name the v0.29.0 archive.
  Docs/assets-only increment.

## [0.29.0] - 2027-01-02

### Fixed

- Fleet manifests (`{"specs":[...]}`) now reject duplicate spec names with an actionable
  error (`fleet manifest has duplicate spec name "x" (hint: give each spec a unique name)`)
  instead of silently double-counting the fleet in `spec validate`, `spec quota`, and
  `audit`. Duplicate node ids were already rejected for router inventories.

## [0.28.0] - 2027-01-02

### Added

- `enxio capsule run <capsule-dir> -- <command> [args...]`: execute a command inside a
  materialized capsule's `work/` directory with a scrubbed environment (inherited `PATH`,
  `HOME`/`TMPDIR`/`TEMP`/`TMP` pointed at `work/`, plus `ENXIO_CAPSULE` and
  `ENXIO_CAPSULE_FINGERPRINT`; other inherited variables are dropped) and hash-chained audit
  records (`exec-start`, `exec-exit` with the child exit code). The capsule is verified
  first (tampered policy or audit trace → rc=1, nothing runs); the child exit code is passed
  through; missing `--` or missing command → rc=2. Output labels isolation honestly
  (`directory+policy`, `network_isolation: none` — default-deny stays declarative policy
  only — and `reality: LOCAL EXECUTION`). `capsule verify` still passes afterwards with the
  grown audit chain. Covered by unit + CLI tests, `scripts/verify.sh` (env scrub sentinel,
  exit-code passthrough, tamper negative) and archive smoke.

## [0.27.0] - 2027-01-02

### Fixed

- `enxio spec validate <file>` now validates fleet manifests (`{"specs":[...]}`) as documented
  in `SPEC_HELP`: each spec is validated (errors prefixed with the file path) and the output
  lists `specs: N` with `spec: <name> os=<os> spec_hash=<hash>` lines plus the SIMULATION
  claim. Single-spec output is unchanged. New `--json` output:
  `{"claim_class":"SIMULATION","spec_count":N,"specs":[{"name","os","spec_hash"}],"valid":true}`.
- `enxio spec show` / `enxio spec plan` on a fleet manifest now fail with an actionable hint
  (`spec <sub> expects a single spec file (hint: fleet manifests are supported by spec
  validate, spec quota, and audit)`) instead of a misleading "missing capacity" error.

## [0.26.0] - 2027-01-02

### Added

- `enxio capsule plan <file> [--check <host>] [--check-port <port>] [--json]`: canonical JSON
  policy plan via `enxio_capsule::plan_json` — allowlist, egress ports, limits, isolation
  class, `network_default=deny`, `claim_class=SIMULATION`, `fingerprint`, optional `checks`
  (`{"allowed":bool,"target":"host:..."|"port:..."}`), `reality`, and `policy_hash`
  (SHA-256 of the canonical body, includes the checks). `--check` and `--check-port` may be
  repeated; all checks are reported in order. Human `capsule plan` output keeps its lines
  and now ends with `policy_hash: …`.

## [0.25.0] - 2027-01-02

### Changed

- README CLI screenshot refreshed from the `v0.24.0` release archive
  (`docs/assets/screenshot-cli.png`, 1460px canvas, ~230 KB): `selfcheck`, `spec plan`,
  `router simulate`, `vault init` + `vault check`, `capsule verify`, and `doctor --state-dir`.
  Temp paths normalized to `/tmp/`; alt text and caption updated to match the image and name
  the v0.24.0 archive. Docs/assets-only increment.

## [0.24.0] - 2027-01-02

### Added

- `enxio doctor [--state-dir <dir>] [--json]`: read-only health check for a state directory
  (default `.enxio`). Checks `heartbeat.json` (daemon status/tick), `spec.json` (parse +
  validate), `inventory.json` (load + validate + opt-in count), `daemon.trace` (proof chain
  verify), and computes `audit_hash` when spec/inventory are valid and the trace is absent or
  valid. Missing optional files are `warn`; unreadable/invalid files or a missing state dir
  are `fail` and exit 1. Prints `ENXIO DOCTOR`, per-check lines, `summary: ok=.. warn=..
  fail=..`, `reality: DIAGNOSTIC (read-only; no network, no secrets)`, and `doctor_hash`
  (SHA-256 of the canonical body); `--json` is canonical.

## [0.23.0] - 2027-01-02

### Changed

- README fleet-view screenshot refreshed from the `v0.22.0` release archive
  (`docs/assets/screenshot-gui-fleet.png`, 920x640, captured under Xvfb with `spec-100tb.json`
  + `router-inventory.json` and a 3-tick daemon): now shows the current header
  (`ENXIO-SERVER v0.22.0`, `view: fleet`) and the `[O/F/A/H] Views` footer with live status
  `daemon=ok tick=3  trace=OK(3)`. Caption names the v0.22.0 archive. Docs/assets-only.

## [0.22.0] - 2027-01-02

### Added

- `enxio vault init <vault.json>`: creates a new empty vault file (`{"secrets":{},"version":1}`)
  with mode 0600 on Unix; refuses to overwrite an existing file (exit 1).
- `enxio vault check <vault.json> <manifest.json>... [--json]`: verifies that every
  `vault:<name>` handle required by the manifests exists as a non-empty entry in the vault
  file, checks the vault file is owner-only (0600) on Unix (too-open permissions exit 1 with
  a `chmod 600` hint), and reports `required`/`present`/`missing`/`unused` counts plus a
  canonical `check_hash`. Missing handles exit 1 listing handle names only; secret values
  are never printed, hashed into output, or echoed in errors.

## [0.21.0] - 2027-01-02

### Changed

- README CLI screenshot refreshed from the `v0.20.0` release archive
  (`docs/assets/screenshot-cli.png`, 1460px canvas, ~244 KB): `selfcheck`, `spec plan`,
  `router simulate` (mock connector, `simulation_hash`), `vault refs` (handles only,
  `refs_hash`), `capsule materialize` + `capsule verify` (`capsule_hash`), and
  `audit --state-dir`. Temp paths normalized to `/tmp/`; alt text and caption updated to
  match the image and name the v0.20.0 archive. Docs/assets-only increment.

## [0.20.0] - 2027-01-02

### Added

- Connector interface in `enxio-router`: `Connector` trait + `MockLoopbackConnector` (offline,
  deterministic, never touches the network) returning `ConnectorReport` per node with
  `executed=false` and `reality=SIMULATION`. Outcomes: `would-connect`, `skipped-retired`,
  `skipped-no-consent`, `blocked-no-vault-ref` (non-vault refs are never echoed).
- `enxio router simulate <manifest> [--json]`: runs the mock connector over every node in
  sorted order. Human output: `ROUTER SIMULATE`, `connector: mock-loopback`, `executed: false`,
  per-node `simulate:` + `detail:` lines, `simulated_connects`, `reality: SIMULATION`, and
  `simulation_hash` (SHA-256 of the canonical simulation body). `--json` includes
  `attestation`, `claim_class`, `reports[]`, `simulated_connects`, and `simulation_hash`.

## [0.19.0] - 2027-01-02

### Added

- `enxio capsule verify <capsule-dir> [--json]` (`enxio_capsule::verify_materialized`): verifies
  a materialized capsule directory — `policy.json` spec validity, stored fingerprint equals
  the recomputed `spec.fingerprint()`, isolation class, `network_default=deny`, `work/` dir
  present, and the `audit.trace` proof chain (must be valid and contain a `materialize`
  record for that fingerprint). Prints `CAPSULE VERIFY` with `fingerprint_ok: true`,
  `audit: OK records=N head=…`, `reality: SIMULATION`, and a `capsule_hash` (SHA-256 of the
  canonical body); `--json` is canonical. Tampered policy/trace or missing dir exits 1;
  missing argument exits 2.

## [0.18.0] - 2027-01-02

### Added

- `enxio vault refs <file>... [--json]`: LTC credential-hygiene inventory. Scans one or more
  JSON manifests for `vault:<name>` handles, lists unique handles sorted with use counts,
  and prints a canonical `refs_hash` (SHA-256 of the body). Malformed handles (empty name,
  uppercase/whitespace/other chars, >64 chars) exit 1 without echoing the value; non-vault
  values are never read into the report or printed. Human output: `VAULT REFS` + `reality:
  REFERENCE CHECK (only vault: handles; no secrets read or printed)`.

## [0.17.1] - 2027-01-02

### Fixed

- OPE-25 (docs/a11y): README alt text for the CLI screenshot still described the older
  v0.12.0 content (`spec diff`, `fleet quota`, `capsule policy`); it now matches the
  refreshed image (`selfcheck`, `spec plan`, `router plan`, `router attest`,
  `router merge --trace`, `audit --state-dir`).

## [0.17.0] - 2027-01-02

### Changed

- README CLI screenshot refreshed from the `v0.16.0` release archive
  (`docs/assets/screenshot-cli.png`, 1460px canvas, ~200 KB): `selfcheck`, `spec plan`
  (`executed: false`, `plan_hash`), `router plan` (`executed=false`), `router attest`,
  `router merge --trace` (`diff_hash` + trace seq/head), and `audit --state-dir` (with
  verified `daemon.trace`). Temp paths normalized to `/tmp/`; caption names the v0.16.0
  archive. Docs/assets-only increment.

## [0.16.0] - 2027-01-02

### Added

- `enxio router plan <manifest> [--json]`: canonical JSON form of the Exodus Router descriptive
  connection plan (`enxio_router::Inventory::plan_json`): connection steps (`action=connect`,
  host/port/user/protocol/`auth_ref` vault handle, `executed=false`), health entries
  (`health_score`/`status`/`reality`), `attestation`, `claim_class=SIMULATION`,
  `reality=SIMULATION (descriptive plan; nothing is executed)`, and a deterministic
  `plan_hash` (SHA-256 of the canonical plan body). Human `router plan` output is unchanged.

## [0.15.1] - 2027-01-02

### Fixed

- OPE-24 (docs): CHANGELOG [0.15.0] and QUALITY Q31 said `spec plan` exits 2 for a missing
  file; the actual behavior is exit 1 with a read hint (exit 2 is for a missing argument),
  consistent with `spec show`/`spec validate` and the Q2 convention. Docs corrected; the CLI
  unit test now also asserts rc=1 for a nonexistent spec path.

## [0.15.0] - 2027-01-02

### Added

- `enxio spec plan <file> [--json]`: deterministic descriptive provisioning plan for an
  Engineered VPS spec (`enxio_core::spec::plan_spec`). Emits ordered steps — `allocate-disk`,
  `allocate-ram`, `allocate-vram`, `allocate-nvme` (virtual quota, cap 100000 GB),
  `os-profile`, one `<mode>-port` step per declared port, and `claim-class` — each marked
  `executed=false`, plus `spec_hash` and a `plan_hash` (SHA-256 of the canonical plan body).
  Human output prints `PROVISION PLAN`, `executed: false`, steps, `reality: SIMULATION`, and
  `plan_hash`; `--json` is canonical. Invalid spec or unreadable/missing file exits 1
  (with an actionable hint); missing argument exits 2.

## [0.14.0] - 2027-01-02

### Added

- README audit-view screenshot `docs/assets/screenshot-gui-audit.png` (920x640, captured live
  from the `v0.13.2` release archive under Xvfb): header `view: audit`, spec/OS/claim, full
  `spec_hash`/`fleet_hash`, 100 TB-capped quota, inventory with `opt_in`, full attestation,
  trace `OK records=2 head=…`, `audit_hash` matching `enxio audit --state-dir`, `SIMULATION`
  reality line, and the live footer `[O/F/A/H] Views | daemon=ok tick=2 trace=OK(2)`.
- Release smoke test now requires `docs/assets/screenshot-gui-audit.png` in the Linux archive
  and checks the README reference; the Windows archive check list includes it too.

## [0.13.2] - 2027-01-02

### Fixed

- OPE-23: the `A` key did not switch to the audit view in the native GUI. The X11 keysym
  dispatch lacked `0x61`/`0x41` and the Win32 virtual-key dispatch lacked `VK_A` (`0x41`).
  Both backends now route through tested helpers — `page_for_keysym(ks)` (X11) and
  `page_for_vk(vk)` (Win32) — instead of matching raw key codes inline, and the unit test
  asserts O/F/A/H lower+upper keysyms and VK codes all agree with `page_for_key`.

## [0.13.1] - 2027-01-02

### Added

- `enxio-app` **audit view** (`--page audit`, `A` key, `Tab` cycle overview -> fleet ->
  audit -> help; `--once --page audit` for deterministic text): reads `spec.json` +
  `inventory.json` + `daemon.trace` from the state dir and prints spec name/OS/claim,
  full `spec_hash`/`fleet_hash`, quota (100 TB cap, `over_target`), inventory counts with
  `opt_in`, full attestation, trace status/records/head, and an `audit_hash` computed by
  the shared `enxio_daemon::audit_body` helper — byte-identical to
  `enxio audit --state-dir <dir> --json`. Invalid or missing inputs show explicit
  `invalid`/`unavailable` lines instead of a hash.
- `enxio-daemon` now exposes `pub fn audit_body(specs, inventory, trace)` shared by the CLI
  and the app (single source of truth for the canonical audit body).
- Footer/help/usage updated for the new view (`[O/F/A/H] Views`).

## [0.13.0] - 2027-01-02

### Added

- `enxio audit --state-dir <dir> [--trace <file>] [--json]`: one-command fleet audit for a
  daemon/app state directory. Reads `<dir>/spec.json` and `<dir>/inventory.json` and
  automatically includes `<dir>/daemon.trace` when present (an explicit `--trace` overrides
  it). Human output adds a `state_dir:` line; `--json` is byte-identical to the explicit
  `audit <spec> <inventory> --trace <dir>/daemon.trace --json` form (same `audit_hash`).
  Mixing `--state-dir` with positional paths is rejected (exit 2); a missing directory or
  missing files exit 1 with an actionable hint.

## [0.12.1] - 2027-01-02

### Changed

- README CLI screenshot refreshed from the `v0.12.0` release archive
  (`docs/assets/screenshot-cli.png`): `selfcheck`, `spec diff`, `spec quota`,
  `router attest`, `router merge --trace` (provenance diff_hash + trace seq/head), and
  `audit` (cross-vision report with `audit_hash` + verified trace). Temp paths normalized
  to `/tmp/`; caption names the v0.12.0 archive.
- Workspace version bumped to 0.12.1 (docs/assets-only increment).

## [0.12.0] - 2027-01-02

### Added

- `enxio audit <spec.json> <inventory.json> [--trace <file>] [--json]`: deterministic fleet
  audit report combining both visions — spec name/spec_hash, fleet quota (100 TB cap,
  `over_target`), inventory node counts by status, opt-in count, attestation, and (with
  `--trace`) verified proof trace record count + head. Human summary or canonical JSON
  including `audit_hash` (SHA-256 of the canonical body); `reality` is explicitly
  `SIMULATION`. Exits 1 when the spec, inventory, or trace is invalid; `--trace` without a
  value or missing args exits 2.
- `AUDIT_HELP` / `enxio audit --help` / `enxio help audit`; root USAGE updated.
- CLI test `audit_cli` (human + JSON, trace valid, tampered trace rc=1, missing value
  rc=2, missing inventory rc=2, help rc=0); `verify.sh` and `smoke-release.sh` cover the
  audit report and deterministic JSON from the release archive.

### Changed

- Workspace version bumped to 0.12.0; QUALITY Q28 added (DONE), ROADMAP and README updated.

## [0.11.1] - 2027-01-02

### Added

- `--trace <file>` provenance extended to `enxio router merge <a> <b> --out <file>` (record
  kind `merge`, payload = diff_hash from the first inventory to the merged result) and
  `enxio router split <manifest> --tag <tag> --out-dir <dir>` (record kind `split`,
  payload = diff_hash from the inventory to the selected subset). Both verify an existing
  trace before writing anything, append atomically, and print `diff_hash` +
  `trace: <path> seq=<n> head=<hash>`; `--trace` without a value is rc=2.
- CLI test `router_merge_split_trace_cli` (seq 1/2, kinds, verify OK, tampered trace aborts
  merge before output, missing trace value rc=2); `verify.sh` and `smoke-release.sh` cover
  the merge/split provenance flow from the release archive.

### Changed

- ROUTER_HELP and root USAGE list `--trace` for merge/split; workspace version bumped to
  0.11.1; QUALITY Q27 evidence extended, ROADMAP updated.

## [0.11.0] - 2027-01-02

### Added

- Built-in mutation provenance: `enxio router reconfigure <manifest> <ops.json> --out <file>
  --trace <file>` appends a `reconfigure` record (payload = the plan `diff_hash`) to a proof
  trace after the output is written, and `enxio router rollback <from> <to> --out <ops.json>
  --trace <file>` appends a `rollback` record (payload = revert `diff_hash`). Both print
  `diff_hash` and `trace: <path> seq=<n> head=<hash>`.
- Trace safety: an existing trace is verified before anything is written — an invalid or
  tampered chain aborts with rc=1 and no output file; trace writes are atomic (tmp + rename).
  `--dry-run` never writes the trace (`trace: skipped (dry-run)`); `--trace` without a value
  is a usage error (rc=2).
- CLI test covers reconfigure/rollback with `--trace` (seq 1/2, kinds, verify OK), dry-run
  not writing the trace, and tampered trace aborting before output. `verify.sh` and
  `smoke-release.sh` cover the flow from the release archive.

### Changed

- ROUTER_HELP and root USAGE list `--trace`; workspace version bumped to 0.11.0; QUALITY
  Q27 added (DONE), ROADMAP and README updated.

## [0.10.1] - 2027-01-02

### Changed

- README fleet-view screenshot refreshed from the `v0.10.0` release archive
  (`docs/assets/screenshot-gui-fleet.png`): now shows the direct-key footer and the live
  status bar (`daemon=ok tick=3  trace=OK(3)`); caption updated to name the archive and
  the footer.
- Workspace version bumped to 0.10.1 (docs/assets-only increment).

## [0.10.0] - 2027-01-02

### Added

- Dynamic GUI footer/status bar: `status_line(state_dir)` reports `daemon=<status> tick=<n>`
  (or `daemon=absent`) and `trace=OK(<records>)` / `trace=INVALID` / `trace=PARSE_ERROR` /
  `trace=none`; both X11 and Win32 draw `footer_line(status)` =
  `[Tab] View  [O/F/H] Views  [T] Theme  [+/-] Text  [R] Refresh  [Q] Quit  |  <status>`
  on every redraw (auto-refresh every 2 s, refresh key, page/theme changes). Status fields
  are sanitized to printable ASCII.
- Unit test covers absent state, live heartbeat + valid trace, footer composition and
  tampered trace (`trace=PARSE_ERROR`).

### Changed

- README desktop section documents the live footer; workspace version bumped to 0.10.0;
  QUALITY Q26 added (DONE), ROADMAP updated.

## [0.9.2] - 2027-01-02

### Changed

- README visual refresh from the `v0.9.1` release archive: `docs/assets/screenshot-cli.png`
  now shows `selfcheck`, `spec diff`, `spec quota`, `router attest`,
  `router check-attestation`, and `capsule plan --check/--check-port`;
  `docs/assets/screenshot-dashboard.png` shows both deterministic text views
  (`--once` overview and `--once --page fleet`). Captions updated to name the archive.
- Workspace version bumped to 0.9.2 (docs/assets-only increment).

## [0.9.1] - 2027-01-02

### Fixed

- `enxio-app --once --page help` now prints the deterministic help text (same lines as the
  GUI help view) instead of silently printing the overview frame (OPE-22 from verifier
  HOME-16). `--once` supports `--page overview|fleet|help` via a shared `once_text` helper.
- Tests: `once_text` covers help/fleet/overview output; `verify.sh` and `smoke-release.sh`
  check `--once --page help` from the release archive.
- Workspace version bumped to 0.9.1.

## [0.9.0] - 2027-01-02

### Added

- Direct view shortcuts in the desktop GUI: `O` overview, `F` fleet, `H` help (case-insensitive
  on X11, virtual-key codes on Win32) in addition to `Tab` cycling; shared
  `page_for_key(char)` helper with unit tests.
- Help view and footer advertise the shortcuts (`Jump : O overview | F fleet | H help`);
  footer text updated on both X11 and Win32.

### Changed

- APP_USAGE and README keys section updated; workspace version bumped to 0.9.0; QUALITY Q25
  added (DONE), ROADMAP updated.

## [0.8.5] - 2027-01-02

### Added

- README visual tour: `docs/assets/screenshot-gui-fleet.png` — real X11 capture of
  `enxio-app --page fleet` from the `v0.8.4` release archive with `spec-100tb.json` +
  `router-inventory.json` in the state dir (capacity, 100 TB-capped quota, ports,
  `spec_hash`, `fleet_hash`, node counts, attestation, nodes with tags, SIMULATION line).
  Included in release archives via `docs/`.

### Changed

- `verify.sh` README visual asset list now covers `screenshot-gui-light.png` and
  `screenshot-gui-fleet.png`.
- Workspace version bumped to 0.8.5.

## [0.8.4] - 2027-01-02

### Added

- `enxio-app` fleet view (third view, `Tab` cycles overview -> fleet -> help):
  reads `spec.json` and `inventory.json` from the state dir and renders deterministic
  ASCII: spec name/OS/claim class, capacity, fleet quota (capped at 100 TB, `over_target`),
  ports, `spec_hash`, `fleet_hash`, inventory node counts by status, attestation, first
  nodes with tags, and an explicit `SIMULATION - descriptive only, no network probe, no
  secrets` line. Missing/invalid files show actionable messages instead of failing.
- `--page fleet` for the GUI and for `--once` text output (`enxio-app --once --page fleet
  --state-dir <dir>`), so the fleet view is testable without a display; help view lists the
  new view.
- `enxio-app` now depends on the workspace `enxio-router` crate (zero external crates).
- Tests: fleet view content (spec/inventory present, missing files), page cycle, invalid
  `--page` rc=2, `--once --page fleet` rc=0; `verify.sh` checks fleet text output;
  `smoke-release.sh` checks fleet `--once` and `--gui --page fleet` under Xvfb.

### Changed

- APP_USAGE and help lines updated; workspace version bumped to 0.8.4; QUALITY Q24 added
  (DONE), ROADMAP and README updated.

## [0.8.3] - 2027-01-02

### Added

- `enxio router reconfigure <manifest> <ops.json> --dry-run`: prints a preview
  (`ROUTER RECONFIGURE (dry-run)`, ops count, from/to attestation, added/removed/changed
  counts, `add:`/`remove:`/`change:` lines, `diff_hash`, `wrote: false`) without writing
  any file; `--out` is optional with `--dry-run` and ignored if combined (still no write).
  Without `--dry-run`, `--out` remains required (rc=2 with hint when missing).
- Provenance workflow documented and verified: reconfigure dry-run `diff_hash` →
  `enxio trace append --kind reconfigure --payload <diff_hash>` → `trace export --json`;
  `verify.sh` checks the payload roundtrip and `valid:true`, `smoke-release.sh` checks
  `--dry-run` from the release archive.
- CLI tests: dry-run without `--out` rc=0, dry-run with `--out` does not create the file,
  reconfigure without `--out`/`--dry-run` rc=2.

### Changed

- ROUTER_HELP and root USAGE updated; workspace version bumped to 0.8.3; QUALITY Q23
  added (DONE), ROADMAP and README updated.

## [0.8.2] - 2027-01-02

### Changed

- Q15 periodic domain research: `docs/INSIGHTS-VPS.md` gains a 2027-01-02 section with ten
  new public 2026 sources (hosthalla, rostr, RackPeek, CoLiPas, starry, kuby, vz, clad,
  forjar, vpscfgfarm) on spec-hash drift, provenance chains, dry-run mutation previews,
  LIFO rollback, and secret hygiene; decisions recorded for upcoming cycles
  (`router reconfigure --dry-run`, provenance via `trace append`, keep FAKTA vs SIMULASI
  labels, keep rollback self-check).
- Workspace version bumped to 0.8.2 (docs-only increment).

## [0.8.1] - 2027-01-02

### Added

- Sprint 2 — Exodus Router plan diff and rollback manifest:
  - `enxio router diff <from> <to> [--json]` computes a deterministic plan diff:
    `added`/`removed` node ids and field-level `changed` entries (`id`, `field`,
    `before`, `after` for host/port/user/auth_ref/consent/tags/capacity/os/status),
    plus `from_attestation`, `to_attestation`, and `diff_hash` (SHA-256 of the canonical
    diff body). Human output lists `add:`/`remove:`/`change:` lines.
  - `enxio router rollback <from> <to> --out <ops.json>` writes reconfigure ops that turn
    `<to>` back into `<from>`: tag/status/capacity changes use targeted ops, structural
    changes (host/port/user/auth_ref/consent/os) use remove+add, missing nodes are added
    and extra nodes removed. The ops are re-applied in-process and must reproduce
    `<from>`'s attestation before the file is written (`verified: true`).
  - `enxio_router::{NodeChange, InventoryDiff, Inventory::diff, Inventory::rollback_ops}`
    and `RouterOp::to_json`; unit test covers diff fields, hash stability, rollback of
    changed/added/removed/structural nodes reproducing the original attestation.
  - CLI tests for diff (human + JSON), rollback + reconfigure roundtrip, missing flags
    (rc=2); `verify.sh` and `smoke-release.sh` cover diff → rollback → reconfigure →
    verify from the release archive.
- ROUTER_HELP and root USAGE list `diff` and `rollback`.

### Changed

- Workspace version bumped to 0.8.1; QUALITY Q22 added (DONE), ROADMAP and README updated.

## [0.8.0] - 2027-01-02

### Added

- Sprint 2 — Exodus Router offline attestation/challenge record:
  - `enxio router attest <manifest> [--out <file>] [--nonce <text>]` builds a canonical
    JSON record `{attestation, challenge, node_count, opt_in_nodes, reality, response}`.
    Without `--nonce` the challenge is derived from the manifest attestation (reproducible);
    `response = SHA-256("enxio-response:" + attestation + ":" + challenge)`. No network
    probe is performed; `reality` is explicitly `SIMULATION` (manifest integrity record).
  - `enxio router check-attestation <manifest> <record.json>` recomputes the attestation,
    response, and node/opt-in counts; prints `ATTESTATION OK` or `ATTESTATION INVALID`
    with an actionable hint (exit 1).
  - `enxio_router::{AttestationRecord, attest_inventory, verify_attestation}` with unit
    tests for roundtrip, nonce challenge, tampered response, and changed manifest.
  - CLI tests for attest/check-attestation, invalid nonce (rc=2), tampered record (rc=1),
    missing record argument (rc=2); `verify.sh` and `smoke-release.sh` cover the flow.
- ROUTER_HELP and root USAGE list the new subcommands.

### Changed

- Workspace version bumped to 0.8.0; QUALITY Q21 added (DONE), ROADMAP and README updated.

## [0.7.3] - 2027-01-02

### Added

- Per-subcommand help (Q18): `enxio <spec|capsule|router|trace|daemon|vm|bench> --help`
  and `enxio help <cmd>` print dedicated usage with subcommands, flags, and examples;
  unknown help topics exit 2 with a clear message.
- Actionable error hints (Q17): validation errors across `enxio-core` (capacity cap,
  slugs, zero capacity, port conflicts, labels, OS profiles, JSON shapes), `enxio-router`
  (consent, node id/host/auth_ref/status, duplicate ids) and `enxio-capsule` (id,
  allowlist wildcard/whitespace, resource bounds) now end with `(hint: ...)` telling the
  user how to fix the value; CLI read/parse errors suggest checking the path and that
  JSON must be integer-only.
- Tests: CLI subcommand help matrix + unknown topic; validation tests assert every
  reported error carries a hint. `verify.sh` and `smoke-release.sh` cover help output
  and hint presence.

### Changed

- Workspace version bumped to 0.7.3; QUALITY Q17 and Q18 DONE.

## [0.7.2] - 2027-01-02

### Added

- `enxio bench [--count <n>] [--json]` (Q19): deterministic large-fleet benchmark.
  Generates `n` (default 120) valid specs via `bench_specs` and `n` opt-in router
  nodes via `bench_inventory`, validates both, computes the fleet quota and inventory
  attestation twice, and reports `fleet_hash`, `quota_hash`, `inventory_attestation`,
  `plan_steps`, `health_nodes`, `deterministic`, `elapsed_ms`. Exit 1 if any generated
  item is invalid or the two runs disagree.
- `scripts/bench.sh`: runs the benchmark twice (120 specs + 120 nodes), asserts
  identical `fleet_hash`/`quota_hash`/`attestation` across runs and `elapsed_ms` under
  `BENCH_MAX_MS` (default 3000 ms); wired into the Linux CI job.
- `verify.sh` and `smoke-release.sh` assert `"deterministic":true`, `"specs":120`,
  `"plan_steps":96` from the release archive.

### Changed

- Workspace version bumped to 0.7.2; QUALITY Q19 DONE.

## [0.7.1] - 2027-01-02

### Fixed

- `enxio trace export --json` now exits 1 when the chain is invalid (`valid:false`),
  matching the human-readable mode and the 0.7.0 release notes (OPE-21 from verifier
  HOME-16). The JSON document is still printed so callers can parse `valid`/`export_hash`.
- CLI test covers the invalid-chain `--json` exit code.
- Workspace version bumped to 0.7.1.

## [0.7.0] - 2027-01-02

### Added

- `enxio trace export <file> [--json]` (Q20): canonical deterministic JSON export of a
  proof trace (`export_hash`, `head`, `records`, `records_count`, `valid`) for pasting
  into PR reviews; human summary otherwise. Exits 1 when the chain is invalid.
- `enxio trace append <file> --kind <kind> --payload <payload>`: appends a record to a
  trace file (creates it if absent), refuses to append to a tampered/invalid chain,
  writes atomically (tmp + rename), prints seq/kind/head.
- `ProofTrace::to_json()` in `enxio-core` with deterministic `export_hash` (SHA-256 of the
  canonical body) and `valid` flag; unit test for export determinism and tamper detection.
- CLI tests for trace append/export/verify, missing flags, tampered chain refusal,
  unknown subcommand; `verify.sh` and `smoke-release.sh` cover export + append.

### Changed

- Workspace version bumped to 0.7.0; QUALITY Q20 DONE.

## [0.6.3] - 2027-01-02

### Added

- README visual tour: `docs/assets/screenshot-gui-light.png` — real X11 capture of
  `enxio-app --theme light --page help` from the `v0.6.2` release archive (high-contrast
  light palette, ASCII-only glyphs, help view with keys, both visions, tools, log/prefs).
  Archived in release assets via `docs/`.

### Changed

- Workspace version bumped to 0.6.3.

## [0.6.2] - 2027-01-02

### Fixed

- Help view title used an em dash (`ENXIO-SERVER — help & about`) that rendered as a missing
  glyph box in core X11 fonts (OPE-20). All static GUI strings are now pure ASCII; a unit
  test asserts the help lines (excluding user paths) are ASCII.
- Workspace version bumped to 0.6.2.

## [0.6.1] - 2027-01-01

### Added

- GUI accessibility (Q9, owner standard): dark/light theme toggle (`T`), text size
  small/normal/large (`+`/`-`), second view `help` switched with `Tab` (keys, vision
  summaries, tools, log/prefs paths). Preferences persist in `~/.enxio/ui.json`.
  Implemented on both Linux X11 (multiple X fonts + dual palettes) and Windows Win32
  (font recreation + dual brushes), with high-contrast light palette.
- CLI flags `--theme dark|light`, `--font-scale 0|1|2`, `--page overview|help` for
  deterministic screenshots/smoke tests; `verify.sh` and `smoke-release.sh` smoke the
  light + large + help combination under Xvfb.
- GUI window title/banner line now reports `theme=... font_scale=... page=...` for smoke
  assertions.

### Changed

- Slug validation errors now mention the 64-character limit (OPE-19).
- Tests for theme/font/page helpers, prefs persistence, help/overview page lines, and
  invalid `--theme`/`--font-scale`/`--page` arguments.
- Workspace version bumped to 0.6.1; README keys section and QUALITY (Q9 DONE) updated.

## [0.6.0] - 2027-01-01

### Added

- Engineered VPS validation rules (Sprint 1, primary):
  - port conflict detection: two ports sharing the same `mode/protocol/port` endpoint are
    rejected (`port conflict: "a" and "b" both use ingress/tcp/443`).
  - slug rules for spec name, port names, label keys, and `custom:<name>` OS profiles
    (lowercase `a-z 0-9 - _ .`, max 64 chars); label values must be non-empty, <= 128 chars,
    without control characters.
  - specs must set at least one capacity dimension > 0.
- JSON export for review workflows (Q20, partial): `enxio spec show --json`,
  `enxio spec diff --json`, `enxio spec quota --json` print canonical JSON (sorted keys,
  deterministic hashes included).
- Tests for port conflicts, label/name slugs, zero capacity, custom OS slugs, and `--json`
  CLI flags; `scripts/verify.sh` checks JSON output keys and rejects an invalid spec with
  clear error text.

### Changed

- Workspace version bumped to 0.6.0; README, ARCHITECTURE, QUALITY (Q20 partial), ROADMAP
  updated.

## [0.5.1] - 2027-01-01

### Added

- `enxio vm verify [<version>]` (and `enxio-launcher verify`): recomputes SHA-256 of every
  installed file recorded in `versions.json`; mismatch or missing file fails with exit 1
  (OPE-18).
- `enxio vm install` / `vm reinstall` verify a source `SHA256SUMS.txt` when present (every
  listed entry must exist and match; mismatch/missing rejected before copying).
- `enxio-launcher launch` verifies the active version's recorded hashes before spawning;
  tampered installs are refused with a clear error.

### Fixed

- CLI (`enxio`, `enxio-serverd`, `enxio-launcher`) no longer panics with "failed printing to
  stdout: Broken pipe" when piped into tools like `head` or `grep -q`; all CLI output uses
  error-tolerant writers (`outln!`/`errln!`).

### Changed

- Tests: tamper detection for installed binaries, bad/missing source checksums, `vm verify`
  CLI; `scripts/verify.sh` and `scripts/smoke-release.sh` assert tamper refusal and launch
  refusal.
- Workspace version bumped to 0.5.1; README and SECURITY updated.

## [0.5.0] - 2027-01-01

### Added

- **Version manager / launcher** — owner directive 2027-01-01 15:38 UTC (OPE-10 / Q7):
  - `enxio vm list|install|use|reinstall|remove|current|data` with `--home <dir>` (default
    `~/.enxio`, override with `ENXIO_HOME`).
  - New binary `enxio-launcher`: overview, pass-through version commands, and
    `launch <app|cli|daemon>` which runs the active version's binary directly.
  - Storage layout: `<home>/versions/<version>/` (binaries + VERSION + SHA256SUMS.txt),
    `<home>/versions.json` (active + per-binary SHA-256), `<home>/current`.
  - **User data safety:** `<home>/data/` is never modified or removed by install, switch,
    reinstall, or remove (unit tests + CLI test + `verify.sh` assert a user file survives);
    removing the active version is refused.
- README: native desktop GUI screenshot (`docs/assets/screenshot-gui.png`, real X11 capture
  of v0.4.0 under Xvfb) and Version manager section (OPE-16 CLOSED); stale "currently
  terminal dashboard" caption removed (OPE-15 CLOSED).
- Release archives: `enxio-launcher` binary, `VERSION` file, `scripts/install-desktop.sh`
  in both Linux and Windows archives (OPE-17 CLOSED) with checksums; `smoke-release.sh`
  installs the archive into a temp `ENXIO_HOME` via `enxio vm install .`, checks
  `enxio-launcher --version` and data preservation, and checks the GUI screenshot asset.

### Changed

- `enxio --help` lists `vm` commands; `docs/QUALITY.md` Q7 DONE; ROADMAP, ARCHITECTURE,
  SECURITY (launcher process spawning documented) updated.
- Workspace version bumped to 0.5.0.

## [0.4.0] - 2027-01-01

### Added

- **Native desktop app (`enxio-app`)** — owner directive 2027-01-01 15:38 UTC (OPE-09):
  - Linux X11 GUI (zero external crates, links libX11): 920×640 window, `_NET_WM_ICON`
    window icon from embedded RGBA data, keyboard `R` refresh / `Q` / `Esc` / window close,
    2 s auto-refresh, high-contrast palette, FAKTA/SIMULASI footer.
  - Windows Win32 GDI GUI compiled with `#![windows_subsystem = "windows"]` (no console
    window on double-click), window + taskbar icon via `CreateIconFromResourceEx` +
    `WM_SETICON`, `R`/`Q`/`Esc` keys, 2 s timer refresh, fatal errors logged and shown in a
    native `MessageBoxW` dialog.
  - Modes: `--gui`, `--gui-exit-after-ms <ms>` (smoke), `--once`, `--tui`, `--version`,
    `--help`; GUI is the default on Windows and on Linux with a display.
  - Fatal errors are never silent: logged to `~/.enxio/logs/enxio-app.log` (override with
    `ENXIO_HOME`), printed to stderr, and shown in a dialog on Windows.
- **App icons** (OPE-11): `assets/icons/enxio.ico` (16–256 px) and
  `enxio-{32,64,128,256,512}.png`, embedded into the app (32×32 RGBA + Windows DIB resource),
  used as window icon on Linux/Windows, shown in README, and shipped in release archives.
- **Linux desktop integration:** `packaging/enxio-app.desktop` (`Terminal=false`) and
  `scripts/install-desktop.sh` (installs binaries to `~/.local/bin`, hicolor icons,
  `~/.local/share/applications/enxio-app.desktop`).
- CI/release Linux install `libx11-dev xvfb` and smoke-test the GUI under `xvfb-run`
  (`gui window created`), plus a no-display error-path check; Windows CI/release smoke-test
  the GUI window creation and fail loudly if it does not start.
- Release archives now include `assets/`, `packaging/`, `scripts/install-desktop.sh` with
  checksums.

### Changed

- CI: macOS job runs on pushes to `main` and manual dispatch only; Linux + Windows gate pull
  requests so macOS runner queue/cancel glitches cannot block merges. Auto-merge waits up to
  ~50 min for green checks before merging.
- `dashboard_lines` is ASCII-only and shared between text frame and GUI; `enxio-app` box
  borders remain aligned.
- Workspace version bumped to 0.4.0; README desktop section + icon; QUALITY/ROADMAP updated.

### Fixed

- CHANGELOG 0.3.2 text now correctly says QUALITY checklist Q1–Q20 (OPE-14).

## [0.3.2] - 2027-01-01

### Added

- `docs/QUALITY.md`: core experience quality checklist (Q1–Q20) per owner directive
  2027-01-01 15:38 UTC, with status/evidence and open items for the desktop app, version
  manager, icons, accessibility, and CRLF-free archives.
- `docs/INSIGHTS-VPS.md`: real-world domain research with linked public sources (VPS fleet
  inventory tools, config drift/visibility pain points, declarative vs imperative IaC) and
  product decisions; README links added.
- `.gitattributes` enforcing LF line endings for text files (and binary marking for
  PNG/GIF/ICO/WebM/MP4) so Linux and Windows archives are byte-identical (OPE-08).
- Windows release smoke now verifies every `SHA256SUMS.txt` entry with `Get-FileHash`.

### Changed

- Refreshed README screenshots and CLI demo clip from real `v0.3.1` archive outputs (aligned
  `enxio-app` header) — OPE-13.
- `scripts/verify.sh` checks quality/domain docs, `.gitattributes`, and LF README.
- Workspace version bumped to 0.3.2.

## [0.3.1] - 2027-01-01

### Added

- Visual documentation in `docs/assets/` embedded directly in README (owner directive
  2027-01-01 14:44 UTC; verifier finding OPE-07):
  - `visions-architecture.gif` (animated two-visions architecture, 91 KB, ≤5 MB) and
    `visions-architecture.svg` (animated SVG with CSS/SMIL motion) plus poster PNG.
  - `screenshot-cli.png` and `screenshot-dashboard.png` rendered from real `v0.3.0` release
    archive outputs (`selfcheck`, `spec diff`, `spec quota`, `capsule plan`, `enxio-app --once`).
  - `cli-demo.webm` + `cli-demo.mp4` (~10 s deterministic CLI walkthrough) and poster PNG.
- Release archives now include all of `docs/` recursively (including `docs/assets/`) with
  checksums; `scripts/smoke-release.sh` verifies visual assets exist, GIF ≤ 5 MB, and README
  embeds; `scripts/verify.sh` checks the same in the repo.

### Fixed

- `enxio-app` header box lines are now padded to the exact frame width (aligned borders).

### Changed

- Workspace version bumped to 0.3.1; README visual tour section; ROADMAP updated.

## [0.3.0] - 2027-01-01

### Added

- Multi-spec fleet quota (Sprint 1, primary): `parse_specs` accepts a single spec or a fleet
  manifest `{ "specs": [ ... ] }`; `fleet_quota(specs)` aggregates raw capacity per dimension,
  caps the virtual quota at the 100 TB (100,000 GB) target, reports `over_target`, and emits an
  order-independent SHA-256 `fleet_hash` over sorted spec hashes + raw/quota totals.
- CLI `enxio spec quota <file> [<file> ...]` (accepts single specs and fleet manifests,
  validates every spec first, exit 2 on missing arguments).
- Example `examples/fleet-specs.json` (2 edge specs, raw disk 240 GB / RAM 12 GB / NVMe 120 GB).
- Tests for fleet sums/caps, order-independent hash, `over_target`, fleet parsing, CLI;
  `scripts/verify.sh` determinism + cap checks.

### Changed

- Workspace version bumped to 0.3.0; docs (ARCHITECTURE, ROADMAP, README) updated.

## [0.2.0] - 2027-01-01

### Added

- Engineered VPS spec diff engine (Sprint 1, primary): `diff_specs(a, b)` in `enxio-core`
  produces deterministic field-level changes in fixed order (name, os, capacity dimensions,
  sorted ports, sorted labels) plus `from_hash`, `to_hash`, and a SHA-256 `diff_hash` over
  the canonical diff.
- CLI `enxio spec diff <from> <to>` printing the deterministic diff and `diff_hash`;
  validates both specs first, exit 2 on missing arguments.
- Unit tests for identical/empty diff, deterministic change ordering, added/removed ports
  and labels; `scripts/verify.sh` determinism and non-empty-diff checks.

### Changed

- Workspace version bumped to 0.2.0; docs (ARCHITECTURE, ROADMAP, README) updated.

## [0.1.1] - 2027-01-01

### Added

- `enxio capsule plan --check-port <port>`: evaluates the capsule egress port allowlist
  (ALLOW/DENY) from the CLI, exposing `CapsuleSpec::port_allowed` with validation of the
  port argument (exit code 2 on invalid input). Covered by unit test and `scripts/verify.sh`.
- Committed `Cargo.lock` and switched CI/release builds to `cargo ... --locked` for
  reproducible builds (verifier finding OPE-04).

### Changed

- Release workflow now writes evidence-based release notes (test suite, CI matrix, archive
  smoke results, SHA-256 of both archives, FAKTA vs SIMULASI labels) — verifier finding OPE-02.
- Removed duplicate `gh pr merge` fallback in `auto-merge.yml` (OPE-05).

### Fixed

- Auto-merge now waits for all non-auto-merge CI checks to complete successfully before
  merging (previously `gh pr merge --auto` merged immediately because the repository has no
  required status checks, racing CI).
- CI checkout fetches `refs/pull/<n>/head` for pull requests instead of the transient
  `refs/pull/<n>/merge` ref, so late-finishing jobs no longer fail with
  `couldn't find remote ref` after a PR merges.

## [0.1.0] - 2027-01-01

### Added

- Bootstrap of the `tonhabits/enxio-server` repository (Apache-2.0).
- Zero-dependency Rust workspace: `enxio-core`, `enxio-capsule`, `enxio-router`,
  `enxio-daemon`, `enxio-app`.
- `enxio-core`: pure-Rust SHA-256, deterministic JSON parser/serializer, hash-chained
  proof trace, and the Engineered VPS spec engine (capacity in GB with the 100 TB = 100,000 GB
  target cap, OS profiles Linux/macOS/Windows/custom, ingress/egress port specs, quota
  computation, honest SIMULATION claim class).
- `enxio-capsule`: deterministic capsule spec with default-deny allowlist network policy,
  port allowlist, fingerprint, materialization into a directory-scoped root, and
  hash-chained audit log.
- `enxio-router`: opt-in VPS inventory manifests (`vault:` credential handles only),
  consent validation, deterministic merge/split/reconfigure operations, attestation hash,
  simulated health report, and non-executing connection plan.
- `enxio-daemon`: `enxio` CLI (selfcheck, spec, capsule, router, trace, daemon status) and
  `enxio-serverd` daemon writing deterministic heartbeats and an audit trace.
- `enxio-app`: `enxio-app` terminal dashboard with `--once` mode and `--version`.
- `scripts/verify.sh` verification suite and GitHub Actions CI (Linux + Windows + macOS),
  auto-merge, and release workflows.
- Documentation: VISION, ARCHITECTURE, SECURITY, ROADMAP, INSIGHTS.
- First public release `v0.1.0` with Linux `.tar.gz` and Windows `.zip` archives and
  archive smoke tests.
