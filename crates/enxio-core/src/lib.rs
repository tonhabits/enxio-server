//! ENXIO-CORE: deterministic primitives for ENXIO-SERVER.
//!
//! Zero external dependencies: pure-Rust SHA-256, strict integer-only JSON,
//! hash-chained proof traces, and the Engineered VPS spec engine.

pub mod json;
pub mod sha256;
pub mod spec;
pub mod trace;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GENESIS_SEED: &str = "enxio-proof-trace-genesis-v1";
