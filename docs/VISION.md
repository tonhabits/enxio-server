# VISION — ENXIO-SERVER

**my vps, your vps, our vps(s)**

ENXIO-SERVER exists to make idle, legitimate VPS capacity usable and to make a "VPS" a
declarative, verifiable specification. It is built by Mulyonoic Press Inc as a perpetual
development–consumer project with deterministic core (CSTLR-CPM) and LTC credential/audit
hygiene.

## Vision 1 — Exodus Router

**Problem.** Operators accumulate VPS instances across providers. Many stay active but idle.
They are scattered across regions, operating systems, and credentials, and there is no
deterministic way to combine, split, or reconfigure them into a coherent working fleet.

**Product.** An inventory-and-orchestration layer for VPS nodes that the operator **owns**
or that have **explicitly opted in**:

- Deterministic inventory manifests with consent proof (`owner` or `explicit-opt-in`).
- Ultra-modular operations: merge fleets, split by tag, retag, change status, rescale capacity.
- Per-node attestation and health records, and a fleet attestation hash.
- Router modules run inside an isolated Rust capsule (directory-scoped env, default-deny
  network allowlist, resource policy, hash-chained audit trail).
- Credentials are referenced through `vault:<name>` handles. Secret material never appears
  in manifests, logs, or the repository.

**Hard limits.** No scanning, no brute force, no access without consent, no credential
reuse, no provider ToS violations. Nodes that fail consent validation are rejected.

**Reality status.** FAKTA: manifests, validation, merge/split/reconfigure, attestation,
capsule policy, audit chain all run deterministically and are covered by tests.
SIMULASI: node health in v0.1.0 is derived from manifest status; no live probe is executed.
Live SSH connector is planned only for operator-registered nodes.

## Vision 2 — Engineered VPS

**Problem.** A VPS is usually an opaque bundle of provider choices. Capacity, OS, and
network ports are not specified declaratively and cannot be verified deterministically.

**Product.** A specification + runtime layer that defines a VPS declaratively:

- Capacity: disk, RAM, VRAM, NVMe (in GB, capped at the 100 TB = 100,000 GB vision target).
- OS profile: Linux, macOS, Windows, or custom.
- Custom ingress/egress ports (name, mode, port, protocol).
- Deterministic spec hash (SHA-256 over canonical JSON), quota computation, and proof trace.
- **0 implan ke lokal**: the spec is self-contained and designed to run as its own ecosystem,
  not to parasitize the operator's local machine.
- **Anti-VM**: no dependency on a traditional hypervisor; the engineered runtime is defined
  by capsule policy and spec, not by a VM image.
- **Global-shared-ecosystem**: nodes share specifications, verification, and protocol across
  OS profiles.

**Target vs reality.** The owner's stated maximum (100 TB disk, 100 TB RAM, 100 TB VRAM,
100 TB NVMe, custom internet ports, any OS) is recorded as the **vision target** and enforced
as the spec cap. It is **not** a claim of physical capacity. Every spec is labeled
`SIMULATION` until a physical provider connector exists and reports measured capacity.
Virtual quotas are deterministic integers: `gb * 1_000_000_000` bytes.

**Reality status.** FAKTA: spec parsing, validation, quota math, canonical hashing, proof
trace, CLI, tests. SIMULASI: physical provisioning of arbitrary OS/capacity/ports; requires
future provider connectors and will be reported with measured evidence when available.

## Product priority

1. **Primary (core of both visions):** spec engine, capsule policy/audit, router manifests,
   deterministic CLI/daemon.
2. **Secondary:** desktop dashboard polish, packaging, service management.
3. **Optional (last):** community, marketplace, shared ecosystem features.

## Principles

- Deterministic zero-LLM core; every operation produces a SHA-256 proof trace.
- Cross-source verification: tests, CLI self-check, archive smoke tests in CI.
- Honest labels: FAKTA vs SIMULASI, never overclaim.
- Local Trusted Core: least privilege, default deny, secrets by reference only.
