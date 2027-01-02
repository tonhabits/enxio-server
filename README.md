# ENXIO-SERVER

<img src="assets/icons/enxio-128.png" width="96" height="96" alt="ENXIO-SERVER icon" align="right">

**my vps, your vps, our vps(s)**

ENXIO-SERVER is a deterministic, zero-LLM control plane for two separate visions:

1. **Exodus Router** — orchestrate existing VPS nodes that you own or that explicitly opt in.
   Ultra-modular: nodes are combined, split, and reconfigured through deterministic manifests.
   Every router module is designed to run inside an isolated Rust-based capsule with an
   allowlist network policy and a hash-chained audit trail.
2. **Engineered VPS** — a declarative specification layer for capacity (disk, RAM, VRAM, NVMe),
   OS profile (Linux, macOS, Windows, custom), and custom ingress/egress ports.
   Specs are deterministic, quota-based, and reported honestly as **SIMULATION** where no
   physical capacity is claimed. The 100 TB per dimension target is a design target, not a
   physical claim.

The project follows **CSTLR-CPM**: deterministic core, zero LLM, SHA-256 proof traces,
cross-source verification, and explicit FAKTA vs SIMULASI labels. Credentials and audit
trails follow **LTC** (Local Trusted Core): secrets never enter manifests, logs, or the repo.

## Visual tour

![ENXIO-SERVER two visions architecture animation](docs/assets/visions-architecture.gif)

*Animated architecture of both visions and the deterministic core. Animated SVG version:
[docs/assets/visions-architecture.svg](docs/assets/visions-architecture.svg).*

![ENXIO-SERVER CLI — selfcheck, spec validate fleet, capsule run, capsule verify, router simulate, doctor](docs/assets/screenshot-cli.png)

*CLI screenshot rendered from real `v0.29.0` release archive output: `selfcheck`,
`spec validate examples/fleet-specs.json` (fleet manifest, `specs: 2`, per-spec `spec_hash`),
`capsule run` (scrubbed env, `exit_code: 0`, `audit: OK records=3`, honest
`network_isolation: none` + `reality: LOCAL EXECUTION`), `capsule verify`
(`fingerprint_ok: true`, `capsule_hash`), `router simulate` (offline mock connector,
`executed: false`, `simulation_hash`), and `doctor --state-dir` (daemon/spec/inventory/trace/audit
checks, `audit_hash`, `summary: ok=5 warn=0 fail=0`, `doctor_hash`).*

![enxio-app terminal dashboard](docs/assets/screenshot-dashboard.png)

*`enxio-app --once` terminal overview (daemon heartbeat, audit trace, vision summaries) and
`enxio-app --once --page fleet` (spec capacity/quota, ports, hashes, inventory nodes and
attestation), rendered from the `v0.9.1` release archive.*

## Desktop app (`enxio-app`)

`enxio-app` ships a **native desktop window** — double-click to open, no terminal or console
window behind it:

- **Windows:** Win32 GDI window compiled with `#![windows_subsystem = "windows"]` (no console),
  window + taskbar icon from the embedded icon resource, fatal errors written to
  `%USERPROFILE%\.enxio\logs\enxio-app.log` and shown in a native dialog.
- **Linux:** X11 window (libX11) with `_NET_WM_ICON` window icon; install the launcher entry
  and icons for your user with `scripts/install-desktop.sh` (creates
  `~/.local/share/applications/enxio-app.desktop` + hicolor icons + `~/.local/bin` binaries).
  Errors are logged to `~/.enxio/logs/enxio-app.log` and printed to stderr.
- **Keys:** `Tab` switch view (overview / fleet / audit / help) or jump directly with
  `O` / `F` / `A` / `H`, `T` toggle dark/light theme, `+` / `-`
  change text size (small/normal/large), `R` refresh, `Q` / `Esc` quit. Theme and text size
  are saved to `~/.enxio/ui.json`. The dashboard auto-refreshes every 2 s and shows daemon
  heartbeat, audit trace status, and both vision summaries; the footer shows a live status
  (`daemon=ok tick=N  trace=OK(records)` or `daemon=absent  trace=none`); the **fleet view** reads
  `spec.json` + `inventory.json` from the state dir and shows capacity, quota (100 TB cap),
  ports, `spec_hash`, `fleet_hash`, node counts by status, attestation, and nodes with tags;
  the **audit view** reads `spec.json` + `inventory.json` + `daemon.trace` and prints the
  full hashes plus an `audit_hash` identical to `enxio audit --state-dir <dir> --json`;
  the help view lists keys, vision summaries, tools, and log/prefs paths.
- **Modes:** `enxio-app` (GUI when a display is available), `--gui`,
  `--theme dark|light`, `--font-scale 0|1|2`, `--page overview|fleet|audit|help`,
  `--gui-exit-after-ms <ms>` (smoke), `--once` (deterministic text frame; `--page fleet`,
  `--page audit`, or `--page help` selects the view), `--tui`
  (interactive terminal), `--version`, `--help`.
- **Icons:** `assets/icons/` — `enxio.ico` (16–256 px), `enxio-{32,64,128,256,512}.png`.
- **Version manager:** `enxio vm` / `enxio-launcher` (see below) manages installed versions
  and launches the active one.

![ENXIO-SERVER native desktop GUI](docs/assets/screenshot-gui.png)

*Real X11 capture of `enxio-app --gui` running from the `v0.4.0` release archive under Xvfb
with live daemon state (`enxio-serverd` heartbeat + inventory/spec hashes + audit trace).*

![ENXIO-SERVER desktop GUI — light theme, help view](docs/assets/screenshot-gui-light.png)

*Same app in **light theme** on the **help view** (`--theme light --page help`), captured
from the `v0.6.2` release archive under Xvfb: high-contrast light palette, ASCII-only
glyphs, keys and both visions listed, log/prefs paths.*

![ENXIO-SERVER desktop GUI — fleet view](docs/assets/screenshot-gui-fleet.png)

*The **fleet view** (`--page fleet`; `Tab` cycles overview → fleet → audit → help and
`O`/`F`/`A`/`H` jump directly), captured from the `v0.22.0` release archive under Xvfb with
`spec-100tb.json` + `router-inventory.json` in the state dir: spec/OS/claim class, capacity
and 100 TB-capped quota, ports, `spec_hash`, `fleet_hash`, node counts by status,
attestation, nodes with tags, the explicit `SIMULATION` reality line, and the live footer
(`[O/F/A/H] Views` + `daemon=ok tick=3  trace=OK(3)`).*

![ENXIO-SERVER desktop GUI — audit view](docs/assets/screenshot-gui-audit.png)

*The **audit view** (`--page audit`, `A` key), captured live from the `v0.13.2` release archive
under Xvfb with `spec-100tb.json` + `router-inventory.json` + `daemon.trace` in the state dir:
spec/OS/claim, full `spec_hash`/`fleet_hash`, 100 TB-capped quota, inventory with `opt_in`,
full attestation, trace `OK records=2 head=…`, the `audit_hash` (identical to
`enxio audit --state-dir <dir> --json`), the explicit `SIMULATION` reality line, and the live
footer (`daemon=ok tick=2  trace=OK(2)`).*

## Version manager / launcher

`enxio vm` (also available through `enxio-launcher`) selects, switches, and reinstalls
versions without touching your data:

```bash
enxio vm install <extracted-release-dir>   # copies binaries + VERSION into ~/.enxio/versions/<v>/
enxio vm list                              # installed versions, active marker, data dir
enxio vm use <version>                     # switch active version (instant)
enxio vm reinstall <version> --from <dir>  # replace binaries of an installed version
enxio vm current                           # print active version
enxio vm data                              # show user data dir + file count/size
enxio vm verify [<version>]                # recompute SHA-256 of installed files
enxio vm remove <version>                  # remove a non-active version
enxio-launcher launch app                  # verify hashes, then launch active version's app
```

- Versions live in `~/.enxio/versions/<version>/` (override home with `ENXIO_HOME` or
  `--home <dir>`); the index is `~/.enxio/versions.json` + `~/.enxio/current`.
- **User data is safe:** everything under `~/.enxio/data/` is never modified or removed by
  install, switch, reinstall, or remove operations (covered by unit tests and `verify.sh`).
- `enxio-launcher` is the small launcher binary: `list`, `install`, `use`, `reinstall`,
  `remove`, `current`, `data`, `verify`, and `launch <app|cli|daemon>` run the active
  version's binary.
- **Integrity:** `vm install` / `vm reinstall` verify every entry of a source
  `SHA256SUMS.txt` when present (mismatch or missing file is rejected); `vm verify`
  recomputes installed SHA-256 hashes against `versions.json`; `launch` refuses to spawn a
  binary whose hash does not match.

### Short CLI demo (WebM / MP4)

[![CLI demo preview](docs/assets/cli-demo-poster.png)](docs/assets/cli-demo.webm)

[Play WebM clip](docs/assets/cli-demo.webm) · [Play MP4 clip](docs/assets/cli-demo.mp4) — ~10 s
walkthrough: `selfcheck` → `spec diff` → `spec quota` → `capsule plan` → `router plan` →
`enxio-serverd` ticks → `enxio-app --once`. All outputs are deterministic and captured from the
`v0.3.1` release archive. Since v0.4.0 `enxio-app` also opens a native desktop window (see
[Desktop app](#desktop-app-enxio-app)).

## Hard boundaries (non-negotiable)

- Only servers **owned by the operator** or with **explicit opt-in** may appear in an inventory.
  The validator rejects any node whose consent is missing.
- **No scanning, no brute force, no unauthorized access, no credential reuse.**
- Router "orchestration" means inventory planning and verification of legitimate nodes.
- Credentials are referenced by `vault:<name>` handles only; the vault itself is external.
- No network probing is performed in v0.1.0. Live SSH connectors are gated on operator-registered
  nodes in a later sprint.

## Workspace

| Crate | Role |
| --- | --- |
| `enxio-core` | Deterministic spec engine, SHA-256, canonical JSON, proof trace |
| `enxio-capsule` | Isolated capsule policy, allowlist evaluation, materialization, audit |
| `enxio-router` | Opt-in VPS inventory manifests, merge/split/reconfigure, attestation |
| `enxio-daemon` | `enxio` CLI + `enxio-serverd` daemon + `enxio-launcher` version manager |
| `enxio-app` | `enxio-app` terminal dashboard |

Zero external crate dependencies: the workspace builds offline with the Rust standard library only.

## Quickstart

```bash
cargo build --workspace

# Deterministic self-check + per-subcommand help
target/debug/enxio selfcheck
target/debug/enxio spec --help
target/debug/enxio help router

# Engineered VPS spec (Vision 2)
target/debug/enxio spec validate examples/spec-100tb.json
target/debug/enxio spec show examples/spec-100tb.json
target/debug/enxio spec validate examples/fleet-specs.json --json
target/debug/enxio spec diff examples/spec-100tb.json examples/spec-small.json
target/debug/enxio spec diff examples/spec-100tb.json examples/spec-small.json --json
target/debug/enxio spec quota examples/fleet-specs.json
# Descriptive Engineered VPS provisioning plan (executed=false, deterministic plan_hash)
target/debug/enxio spec plan examples/spec-100tb.json --json

# Exodus Router inventory (Vision 1)
target/debug/enxio router verify examples/router-inventory.json
target/debug/enxio router plan examples/router-inventory.json
# Same plan as canonical JSON (steps + health, executed=false, deterministic plan_hash)
target/debug/enxio router plan examples/router-inventory.json --json
# Offline mock-connector simulation per node (executed=false, SIMULATION, simulation_hash)
target/debug/enxio router simulate examples/router-inventory.json --json
target/debug/enxio router attest examples/router-inventory.json --out /tmp/att.json
target/debug/enxio router check-attestation examples/router-inventory.json /tmp/att.json
target/debug/enxio router diff examples/router-inventory.json examples/router-inventory-extra.json
target/debug/enxio router rollback examples/router-inventory.json examples/router-inventory-extra.json --out /tmp/rollback.json
target/debug/enxio router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --dry-run
target/debug/enxio router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --out /tmp/changed.json --trace /tmp/review.trace

# Capsule (isolated virtual env)
target/debug/enxio capsule plan examples/capsule.json --check api.example.com --check-port 443 --json
target/debug/enxio capsule materialize examples/capsule.json --root /tmp/enxio-caps
# Verify a materialized capsule dir (fingerprint, default-deny, work dir, audit trace)
target/debug/enxio capsule verify /tmp/enxio-caps/capsules/<fingerprint> --json
# Run a command inside the capsule work dir (scrubbed env, exec-start/exec-exit audit records)
target/debug/enxio capsule run /tmp/enxio-caps/capsules/<fingerprint> -- sh -c 'echo hello > run.txt'
# Opt-in Linux network namespace (user+net via unshare -rn; probed first, honest failure)
target/debug/enxio capsule run /tmp/enxio-caps/capsules/<fingerprint> --net-none -- sh -c 'echo isolated'
# Honest local isolation capability matrix (probe result + capabilities_hash)
target/debug/enxio capsule capabilities --json

# Large-fleet benchmark (Q19): 120 specs + 120 router nodes, deterministic hashes
target/debug/enxio bench --count 120 --json

# Fleet audit report (both visions in one deterministic report)
target/debug/enxio audit examples/spec-100tb.json examples/router-inventory.json --json

# Proof trace (CSTLR-CPM): verify, export for PR review, append
target/debug/enxio trace export /tmp/enxio-state/daemon.trace --json
target/debug/enxio trace append /tmp/review.trace --kind review --payload 'pr=1'
target/debug/enxio trace verify /tmp/review.trace
# Provenance: record a plan change's diff_hash in the trace for PR review
target/debug/enxio trace append /tmp/review.trace --kind reconfigure --payload "$(target/debug/enxio router reconfigure examples/router-inventory.json examples/reconfigure-ops.json --dry-run | awk '/^diff_hash: /{print $2}')"

# Daemon + dashboard
target/debug/enxio-serverd --state-dir /tmp/enxio-state --ticks 3 --interval-ms 0
target/debug/enxio daemon status --state-dir /tmp/enxio-state
# One-command audit of a whole state dir (spec.json + inventory.json + daemon.trace)
target/debug/enxio audit --state-dir /tmp/enxio-state --json
# Read-only health check of a state dir (daemon, spec, inventory, trace, audit)
target/debug/enxio doctor --state-dir /tmp/enxio-state

# Vault handle inventory (lists vault:<name> refs only, never secret values)
target/debug/enxio vault refs examples/router-inventory.json --json
# Create an empty 0600 vault file and verify manifests' handles exist in it
target/debug/enxio vault init /tmp/enxio-vault.json
target/debug/enxio vault check /tmp/enxio-vault.json examples/router-inventory.json --json
target/debug/enxio-app --once --state-dir /tmp/enxio-state
target/debug/enxio-app --state-dir /tmp/enxio-state   # native desktop GUI (needs display)
```

Run the full verification suite:

```bash
bash scripts/verify.sh
```

## Releases

Each release ships Linux (`enxio-<tag>-linux-x86_64.tar.gz`) and Windows
(`enxio-<tag>-windows-x86_64.zip`) archives with `enxio`, `enxio-serverd`, `enxio-app`,
docs, examples, and `SHA256SUMS.txt`. The release workflow smoke-tests the archives
before uploading them.

## Docs

- [docs/VISION.md](docs/VISION.md)
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- [docs/SECURITY.md](docs/SECURITY.md)
- [docs/ROADMAP.md](docs/ROADMAP.md)
- [docs/INSIGHTS.md](docs/INSIGHTS.md)
- [docs/INSIGHTS-VPS.md](docs/INSIGHTS-VPS.md) — real-world domain research
- [docs/QUALITY.md](docs/QUALITY.md) — core experience quality checklist
- [CHANGELOG.md](CHANGELOG.md)

## License

Apache-2.0. See [LICENSE](LICENSE).
