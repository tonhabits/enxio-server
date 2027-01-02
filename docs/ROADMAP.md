# ROADMAP — ENXIO-SERVER

Priority order: **primary** (core of both visions) → **secondary** (dashboard/packaging) →
**optional** (community/marketplace).

## Sprint 0 — Bootstrap (v0.1.0) — DONE

- Public repo, Apache-2.0, docs set (VISION, ARCHITECTURE, SECURITY, ROADMAP, INSIGHTS).
- Rust workspace: enxio-core, enxio-capsule, enxio-router, enxio-daemon, enxio-app.
- CLI `enxio`, daemon `enxio-serverd`, dashboard `enxio-app`.
- `scripts/verify.sh`, CI (Linux/Windows/macOS), auto-merge, release workflow.
- Release v0.1.0 Linux `.tar.gz` + Windows `.zip` + archive smoke tests.

## Sprint 1 — Engineered VPS core (primary)

- [DONE v0.2.0] Spec diff engine: `diff_specs(a, b)` deterministic change list + `diff_hash`;
  CLI `enxio spec diff <from> <to>`.
- [DONE v0.3.0] Multi-spec fleet manifests (`specs[]`) with aggregate quota accounting and per-dimension caps; CLI `enxio spec quota`.
- [DONE v0.6.0] Spec validation rules: port endpoint conflicts, slug rules for spec/port/
  label/OS names, label value rules, at least one capacity dimension > 0.
- [DONE v0.6.0] `spec show/diff/quota --json` canonical JSON export.
- [DONE v0.7.0] Proof trace export/import in CLI (`enxio trace append/export`), `enxio trace --json`.

## Sprint 2 — Exodus Router core (primary)

- Inventory manifest v2: node groups, region tags, capacity pools.
- Attestation workflow: deterministic challenge/response record format (offline verifiable).
- Capsule policy enforcement helpers and audit event catalog.
- Live connector interface (trait) with a local loopback/SSH mock for tests; no real network
  access until the operator registers a node in the vault.
- Router plan diff and rollback manifests.

## Sprint 3 — Capsule hardening (primary)

- Linux namespace/cgroup execution path (opt-in, privileged) with tests on CI where possible.
- Windows Job Object isolation research; honest capability matrix per OS.
- Credential vault file format (0600) with reference resolution and redaction tests.

## Sprint 4 — Secondary

- [DONE v0.3.1] README visual documentation: animated architecture GIF/SVG, CLI/dashboard
  screenshots, short WebM/MP4 CLI demo in `docs/assets/` (included in release archives).
- [DONE v0.4.0] Native desktop GUI (Linux X11 + Windows Win32, no console), app icons,
  `.desktop` entry + `install-desktop.sh`, error log/dialog.
- [DONE v0.5.0] Version manager/launcher (`enxio vm` + `enxio-launcher`): list, install, use,
  reinstall, remove, current, data, launch; user data under `~/.enxio/data/` preserved.
- [DONE v0.6.1] GUI accessibility: dark/light theme, text size small/normal/large, help view
  via `Tab`, persisted prefs, high-contrast light palette.
- [DONE v0.6.2] GUI text hardening: ASCII-only static strings (OPE-20), help title fix.
- [DONE v0.6.3] README light-theme/help screenshot (`docs/assets/screenshot-gui-light.png`).
- [DONE v0.7.0] Q20: `enxio trace export [--json]` (canonical JSON + export_hash) and `enxio trace append` (tamper-refusing, atomic).
- [DONE v0.7.2] Q19: deterministic large-fleet benchmark (`enxio bench --count 120 --json`, `scripts/bench.sh` in CI).
- [DONE v0.7.3] Q17 actionable error hints + Q18 per-subcommand help (`--help`, `enxio help <cmd>`).
- [DONE v0.8.0] Sprint 2: router attestation/challenge record (`router attest`, `router check-attestation`).
- [DONE v0.8.1] Sprint 2: router plan diff (`router diff [--json]`) and rollback manifest (`router rollback --out`).
- [DONE v0.8.2] Q15 periodic research refresh (`docs/INSIGHTS-VPS.md` 2027-01-02).
- [DONE v0.8.3] `router reconfigure --dry-run` preview + provenance workflow via `trace append`.
- [DONE v0.9.0] GUI direct view keys `O`/`F`/`H` + footer/help shortcuts.
- [DONE v0.9.1] `enxio-app --once --page help` deterministic help text.
- [DONE v0.10.0] Dynamic GUI footer status (daemon heartbeat + trace) — Q26.
- [DONE v0.11.0] Provenance `--trace` for `router reconfigure`/`rollback` — Q27.
- [DONE v0.11.1] Provenance `--trace` for `router merge`/`split`.
- [DONE v0.12.0] `enxio audit` cross-vision deterministic report — Q28.
- [DONE v0.12.1] README CLI screenshot refreshed from the v0.12.0 archive.
- [DONE v0.13.0] `enxio audit --state-dir <dir>` (auto `daemon.trace`) — Q29.
- [DONE v0.13.1] Audit view in `enxio-app` (`--page audit`, `A` key, audit_hash matches CLI) — Q30.
- [DONE v0.13.2] OPE-23 fixed: `A` key dispatch in X11 + Win32 via tested `page_for_keysym`/`page_for_vk`.
- [DONE v0.14.0] Audit-view screenshot in README (`docs/assets/screenshot-gui-audit.png`, live v0.13.2 capture).
- [DONE v0.15.0] `enxio spec plan` deterministic descriptive provisioning plan (`executed=false`, `plan_hash`) — Q31.
- [DONE v0.15.1] OPE-24 fixed (docs): `spec plan` missing file exit code documented as 1 (hint), 2 only for missing argument.
- [DONE v0.16.0] `enxio router plan --json` canonical plan body + `plan_hash` — Q32.
- [DONE v0.17.0] README CLI screenshot refreshed from the v0.16.0 archive (spec plan, router plan, audit --state-dir).
- [DONE v0.17.1] OPE-25 fixed: README CLI screenshot alt text matches the refreshed image.
- [DONE v0.18.0] `enxio vault refs` credential-handle inventory with `refs_hash` (no secrets) — Q33.
- [DONE v0.19.0] `enxio capsule verify` materialized-capsule integrity check with `capsule_hash` — Q34.
- [DONE v0.20.0] Connector trait + offline `MockLoopbackConnector`; `enxio router simulate` with `simulation_hash` — Q35.
- [DONE v0.21.0] README CLI screenshot refreshed from the v0.20.0 archive (router simulate, vault refs, capsule verify, audit --state-dir).
- [DONE v0.22.0] Vault file format (0600) + `enxio vault init` / `enxio vault check` reference resolution with redaction — Q36.
- [DONE v0.23.0] README fleet-view screenshot refreshed from the v0.22.0 archive (current header + `[O/F/A/H]` footer).
- [DONE v0.24.0] `enxio doctor` read-only state-dir health check with `doctor_hash` — Q37.
- [DONE v0.25.0] README CLI screenshot refreshed from the v0.24.0 archive (vault init/check, capsule verify, doctor).
- [DONE v0.26.0] `enxio capsule plan --json` canonical policy plan + `policy_hash` — Q38.
- [DONE v0.27.0] `spec validate` fleet-manifest support + `--json`; clearer single-spec hints for `show`/`plan` — Q39.
- [DONE v0.28.0] `enxio capsule run` — execute in capsule `work/` with scrubbed env + hash-chained `exec-start`/`exec-exit` audit records — Q40.
- [DONE v0.29.0] Reject duplicate spec names in fleet manifests (`spec validate`, `spec quota`, `audit`) — Q41.
- [DONE v0.30.0] README CLI screenshot refreshed from the v0.29.0 archive (fleet validate, capsule run, capsule verify, router simulate, doctor).
- [DONE v0.31.0] Opt-in Linux user+net namespace for `capsule run --net-none` (`unshare -rn`, probed first, honest capability failure) — Q42.
- [DONE v0.32.0] `capsule capabilities [--json]` machine-readable honest isolation capability matrix + `capabilities_hash` — Q43.
- [NEXT] cgroup/mount/pid namespace hardening; further primary features.
- Service install helpers (systemd user unit / Windows Task Scheduler script).
- Packaging polish: installers, completion scripts.

## Sprint 5 — Optional

- Community manifest registry and sharing workflow (opt-in, no secrets).
- Marketplace concepts for capsules/specs, only after primary and secondary are stable.

## Perpetual cycle

Each increment: small focused change → tests → docs + CHANGELOG + version → PR → release
assets → archive smoke test. FAKTA vs SIMULASI labels are updated in every release note.
