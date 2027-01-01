# INSIGHTS — ENXIO-SERVER

Living notes on real-world needs, developer/consumer signals, and product implications.
Updated incrementally; each entry names its evidence class (FAKTA / SIMULASI / HIPOTESIS).

## 2027-01-01 — Bootstrap observations

- **Fragmented idle capacity is common (HIPOTESIS, widely reported).** Operators often hold
  multiple small VPS instances from trials, free tiers, or legacy projects. The pain is not
  raw capacity but *coordination*: inventory, consent, configuration drift, and audit.
  Implication: Exodus Router must lead with deterministic inventory manifests and attestation,
  not with automated access. Trust is the product.
- **"VPS as spec" is a real developer need (FAKTA within this repo).** Declarative specs for
  capacity/OS/ports make it possible to diff, hash, and verify infrastructure intent. Our
  v0.1.0 spec engine already produces stable SHA-256 hashes over canonical JSON.
- **Honesty is a differentiator (HIPOTESIS).** Marketing "100 TB RAM" without qualification
  destroys trust. Recording 100 TB as a capped vision target and labeling every spec as
  SIMULATION until a physical connector measures it keeps claims auditable.
- **Zero dependencies = verifiable supply chain (FAKTA).** The workspace builds with `std`
  only; SHA-256 and JSON are implemented in-crate and covered by standard test vectors.
  This makes offline builds and cross-OS release archives trivial.
- **Credentials must never travel with manifests (FAKTA, security principle).** The `vault:`
  reference format turns "don't leak secrets" into a validator rule, which is testable.

## 2027-01-01 — Domain research moved to `docs/INSIGHTS-VPS.md`

Real-world research for Exodus Router and Engineered VPS (fleet inventory tools, config drift,
declarative IaC standards, desktop/version-manager expectations) now lives in
[`docs/INSIGHTS-VPS.md`](INSIGHTS-VPS.md) with linked sources and product decisions. Quality
checklist: [`docs/QUALITY.md`](QUALITY.md).

## Next signals to watch

- Which OS profiles operators actually request (Linux dominates; Windows/macOS niche).
- Whether capsule users need kernel namespace isolation before any live connector work.
- Feedback from real VPS inventories (consent metadata, tags, capacity units in GB vs TB).
