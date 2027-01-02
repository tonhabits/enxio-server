//! ENXIO-DAEMON: CLI (`enxio`), daemon (`enxio-serverd`), version manager (`enxio-launcher`).

pub mod vm;

macro_rules! outln {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}

macro_rules! errln {
    ($($arg:tt)*) => {{
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}

use enxio_capsule::{append_audit, materialize, plan_json as capsule_plan_json, probe_capabilities, run_in_capsule_with, verify_materialized, CapsuleSpec};
use enxio_core::json::{self, Value};
use enxio_core::sha256::sha256_hex;
use enxio_core::spec::{
    bench_specs, diff_specs, fleet_quota, parse_specs, plan_spec, Capacity, OsProfile, PortSpec,
    VpsSpec, TARGET_GB,
};
use enxio_core::trace::ProofTrace;
use enxio_core::VERSION;
use enxio_router::{
    attest_inventory, bench_inventory, verify_attestation, AttestationRecord, Inventory, RouterOp,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

pub const USAGE: &str = "\
enxio — ENXIO-SERVER deterministic CLI (CSTLR-CPM)

USAGE:
  enxio --version | version
  enxio selfcheck
  enxio spec validate <file>
  enxio spec show <file> [--json]
  enxio spec diff <from> <to> [--json]
  enxio spec quota <file> [<file> ...] [--json]
  enxio spec plan <file> [--json]
  enxio capsule plan <file> [--check <host>] [--check-port <port>] [--json]
  enxio capsule materialize <file> --root <dir>
  enxio capsule verify <dir> [--json]
  enxio capsule run <dir> [--net-none] -- <command> [args...]
  enxio capsule capabilities [--json]
  enxio router verify <manifest>
  enxio router plan <manifest> [--json]
  enxio router simulate <manifest> [--json]
  enxio router merge <a> <b> --out <file> [--trace <file>]
  enxio router split <manifest> --tag <tag> --out-dir <dir> [--trace <file>]
  enxio router reconfigure <manifest> <ops.json> [--out <file>] [--dry-run] [--trace <file>]
  enxio router attest <manifest> [--out <file>] [--nonce <text>]
  enxio router check-attestation <manifest> <record.json>
  enxio router diff <from> <to> [--json]
  enxio router rollback <from> <to> --out <ops.json> [--trace <file>]
  enxio trace verify <file>
  enxio trace export <file> [--json]
  enxio trace append <file> --kind <kind> --payload <payload>
  enxio bench [--count <n>] [--json]
  enxio audit <spec.json> <inventory.json> [--trace <file>] [--json]
  enxio audit --state-dir <dir> [--trace <file>] [--json]
  enxio vault refs <file>... [--json]
  enxio vault init <vault.json>
  enxio vault check <vault.json> <manifest.json>... [--json]
  enxio doctor [--state-dir <dir>] [--json]
  enxio daemon status --state-dir <dir>
  enxio vm list [--home <dir>]
  enxio vm install <dir> [--as <version>] [--force] [--home <dir>]
  enxio vm use <version> [--home <dir>]
  enxio vm reinstall <version> --from <dir> [--home <dir>]
  enxio vm remove <version> [--home <dir>]
  enxio vm current [--home <dir>]
  enxio vm data [--home <dir>]
  enxio vm verify [<version>] [--home <dir>]

Hard boundaries: opt-in nodes only, no scanning, no secrets in manifests,
vault: references only. Specs are SIMULATION virtual quotas unless a physical
connector reports measured capacity.
";

pub const SPEC_HELP: &str = "\
usage: enxio spec <subcommand> [args]

  validate <file>              validate a spec or fleet manifest (prints errors + hints)
  show <file> [--json]         render one spec (human or canonical JSON)
  diff <from> <to> [--json]    deterministic diff between two specs
  quota <file>... [--json]     aggregate fleet quota, capped at 100 TB (100000 GB)
  plan <file> [--json]         deterministic descriptive provisioning plan
                               (executed=false, plan_hash; nothing is provisioned)

Examples:
  enxio spec validate examples/spec-100tb.json
  enxio spec diff examples/spec-100tb.json examples/spec-small.json --json
  enxio spec quota examples/fleet-specs.json
";

pub const CAPSULE_HELP: &str = "\
usage: enxio capsule <subcommand> [args]

  plan <file> [--check <host>] [--check-port <port>] [--json]
                               default-deny allowlist policy check (descriptive);
                               --json adds canonical policy plan + policy_hash
  materialize <file> --root <dir>
                               write the capsule directory + audit trace (directory+policy isolation)
  verify <capsule-dir> [--json]
                               verify a materialized capsule: policy fingerprint, isolation class,
                               default-deny network policy, work dir, audit trace chain;
                               prints capsule_hash
  run <capsule-dir> [--net-none] -- <command> [args...]
                               execute a command in the capsule work dir with a scrubbed env
                               (PATH/HOME/TMPDIR + ENXIO_CAPSULE handles only) and hash-chained
                               exec-start/exec-exit audit records; exits with the child code;
                               isolation is directory+policy only by default; --net-none (Linux,
                               opt-in) wraps the command in a user+net namespace via
                               `unshare -rn` (loopback only; probed first, honest failure)
  capabilities [--json]        probe local isolation capabilities honestly (env scrub,
                               Linux user+net namespace via `unshare -rn`, cgroups/mount/pid
                               and Windows job objects not implemented); prints capabilities_hash

Example:
  enxio capsule plan examples/capsule.json --check api.example.com
";

pub const ROUTER_HELP: &str = "\
usage: enxio router <subcommand> [args]

  verify <manifest>            validate an opt-in inventory (consent, vault: refs, no secrets)
  plan <manifest> [--json]     descriptive connection plan (executed=false, nothing runs;
                               --json adds canonical steps/health + plan_hash)
  simulate <manifest> [--json] offline mock-connector simulation per node
                               (executed=false, reality=SIMULATION, simulation_hash;
                               no network activity)
  merge <a> <b> --out <file> [--trace <file>]
                               merge two inventories (duplicate ids must agree)
  split <manifest> --tag <tag> --out-dir <dir> [--trace <file>]
                               split nodes by tag into in/out inventories
                               (--trace appends a merge/split record with the diff_hash)
  reconfigure <manifest> <ops.json> [--out <file>] [--dry-run] [--trace <file>]
                               apply add/remove/retag operations deterministically;
                               --dry-run prints the diff + result attestation without writing;
                               --trace appends a reconfigure record (payload = diff_hash)
                               to a proof trace after the output is written
  attest <manifest> [--out <file>] [--nonce <text>]
                               build an offline attestation/challenge record (manifest
                               hash + opt-in counts; no network probe performed)
  check-attestation <manifest> <record.json>
                               verify a recorded attestation against the current manifest
  diff <from> <to> [--json]    deterministic plan diff: added/removed nodes + field changes
  rollback <from> <to> --out <ops.json> [--trace <file>]
                               write reconfigure ops that turn <to> back into <from>
                               (verified by re-applying them before writing; --trace
                               appends a rollback record with the revert diff_hash)

Example:
  enxio router verify examples/router-inventory.json
  enxio router attest examples/router-inventory.json --out /tmp/att.json
  enxio router check-attestation examples/router-inventory.json /tmp/att.json
  enxio router diff examples/router-inventory.json /tmp/merged.json
  enxio router rollback examples/router-inventory.json /tmp/merged.json --out /tmp/rollback.json
";

pub const TRACE_HELP: &str = "\
usage: enxio trace <subcommand> <file> [args]

  verify <file>                verify the SHA-256 hash chain
  export <file> [--json]       export canonical JSON (export_hash, head, records, valid)
  append <file> --kind <kind> --payload <payload>
                               append a record (refuses tampered chains, atomic write)

Example:
  enxio trace append /tmp/review.trace --kind review --payload 'pr=1'
";

pub const DAEMON_HELP: &str = "\
usage: enxio daemon status --state-dir <dir>

Prints the daemon heartbeat and audit trace status for a state directory.
";

pub const VM_HELP: &str = "\
usage: enxio vm <subcommand> [args] [--home <dir>]

  list                         installed versions, active marker, data dir
  install <dir> [--as <version>] [--force]
                               install binaries + VERSION from an extracted release
  use <version>                switch the active version (user data untouched)
  reinstall <version> --from <dir>
                               replace binaries of an installed version
  remove <version>             remove a non-active version
  current                      print the active version
  data                         show the user data dir + file count/size
  verify [<version>]           recompute SHA-256 of installed files

Example:
  enxio vm install ./enxio-v0.7.3-linux-x86_64
";

pub const BENCH_HELP: &str = "\
usage: enxio bench [--count <n>] [--json]

Deterministic large-fleet benchmark: generates n specs and n opt-in router nodes
(default 120), validates both, computes quota + attestation twice and reports
fleet_hash, quota_hash, inventory_attestation, plan_steps, deterministic, elapsed_ms.
";

pub const AUDIT_HELP: &str = "\
usage: enxio audit <spec.json> <inventory.json> [--trace <file>] [--json]
       enxio audit --state-dir <dir> [--trace <file>] [--json]

Deterministic fleet audit report: validates the spec (or fleet manifest) and the
opt-in inventory, aggregates quota (100 TB cap), spec_hash/fleet_hash, inventory
node counts, opt-in nodes, attestation, and (with --trace) the proof trace head
and record count. Prints a human summary or canonical JSON with audit_hash.
With --state-dir, reads <dir>/spec.json and <dir>/inventory.json and uses
<dir>/daemon.trace automatically when present (unless --trace overrides it).
Exits 1 when the spec, inventory, or trace is invalid.
";

pub const VAULT_HELP: &str = "\
usage: enxio vault refs <file>... [--json]
       enxio vault init <vault.json>
       enxio vault check <vault.json> <manifest.json>... [--json]

refs   Scan JSON manifests for vault:<name> handles; list unique handles with use
       counts and a refs_hash. Only handles are printed.
init   Create a new empty vault file (version 1, secrets {}) with mode 0600 on Unix;
       refuses to overwrite an existing file.
check  Verify every vault:<name> handle required by the manifests exists in the vault
       file, and that the vault file is 0600 on Unix. Prints present/missing/unused
       counts and check_hash. Secret values are never printed or hashed into output.
Exits 1 on unreadable/invalid JSON, malformed handles, missing refs, or unsafe perms.
";

pub const DOCTOR_HELP: &str = "\
usage: enxio doctor [--state-dir <dir>] [--json]

Read-only health check for a state directory (default .enxio): daemon heartbeat,
spec.json, inventory.json, daemon.trace proof chain, and (when ready) the audit_hash.
Reports ok/warn/fail checks and a doctor_hash. Missing optional files are warnings;
unreadable/invalid files are failures. Exits 1 when any check fails.
";

fn subcommand_help(name: &str) -> Option<&'static str> {
    match name {
        "spec" => Some(SPEC_HELP),
        "capsule" => Some(CAPSULE_HELP),
        "router" => Some(ROUTER_HELP),
        "trace" => Some(TRACE_HELP),
        "daemon" => Some(DAEMON_HELP),
        "vm" => Some(VM_HELP),
        "bench" => Some(BENCH_HELP),
        "audit" => Some(AUDIT_HELP),
        "vault" => Some(VAULT_HELP),
        "doctor" => Some(DOCTOR_HELP),
        _ => None,
    }
}

fn read_json(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("read {}: {} (hint: check the path and that the file exists)", path, e))?;
    json::parse(&text)
        .map_err(|e| format!("parse {}: {} (hint: JSON must be valid and integer-only)", path, e))
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            return args.get(i + 1).cloned();
        }
        i += 1;
    }
    None
}

fn flag_values(args: &[String], flag: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            if let Some(v) = args.get(i + 1) {
                out.push(v.clone());
            }
        }
        i += 1;
    }
    out
}

fn positionals(args: &[String], skip_after: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if skip_after.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with("--") {
            i += 1;
            continue;
        }
        out.push(a.clone());
        i += 1;
    }
    out
}

pub fn run_cli(args: &[String]) -> i32 {
    let argv: Vec<String> = args.to_vec();
    if argv.is_empty() {
        print!("{}", USAGE);
        return 0;
    }
    match argv[0].as_str() {
        "--version" | "-V" | "version" => {
            outln!("enxio {}", VERSION);
            0
        }
        "--help" | "-h" | "help" => {
            if argv.len() > 1 {
                if let Some(text) = subcommand_help(&argv[1]) {
                    print!("{}", text);
                    return 0;
                }
                errln!(
                    "error: unknown help topic {:?} (try: spec, capsule, router, trace, daemon, vm, bench, audit, vault, doctor)",
                    argv[1]
                );
                return 2;
            }
            print!("{}", USAGE);
            0
        }
        "selfcheck" => cmd_selfcheck(),
        "spec" => cmd_spec(&argv[1..]),
        "capsule" => cmd_capsule(&argv[1..]),
        "router" => cmd_router(&argv[1..]),
        "trace" => cmd_trace(&argv[1..]),
        "bench" => cmd_bench(&argv[1..]),
        "audit" => cmd_audit(&argv[1..]),
        "vault" => cmd_vault(&argv[1..]),
        "doctor" => cmd_doctor(&argv[1..]),
        "daemon" => cmd_daemon(&argv[1..]),
        "vm" => cmd_vm(&argv[1..]),
        other => {
            errln!("error: unknown command {:?}", other);
            eprint!("{}", USAGE);
            2
        }
    }
}

fn cmd_selfcheck() -> i32 {
    let digest = sha256_hex(b"abc");
    if digest != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" {
        errln!("SELFCHECK FAIL: sha256 vector mismatch");
        return 1;
    }
    let spec = VpsSpec {
        name: "selfcheck".to_string(),
        capacity: Capacity::new(TARGET_GB, TARGET_GB, TARGET_GB, TARGET_GB),
        os: OsProfile::Linux,
        ports: vec![PortSpec {
            name: "https".to_string(),
            mode: "ingress".to_string(),
            port: 443,
            protocol: "tcp".to_string(),
        }],
        labels: BTreeMap::new(),
    };
    let errors = spec.validate();
    if !errors.is_empty() {
        errln!("SELFCHECK FAIL: spec errors: {}", errors.join("; "));
        return 1;
    }
    let mut trace = ProofTrace::new();
    trace.append("selfcheck", &spec.spec_hash());
    if let Err(e) = trace.verify() {
        errln!("SELFCHECK FAIL: trace: {}", e);
        return 1;
    }
    let roundtrip = match ProofTrace::from_text(&trace.to_text()) {
        Ok(t) => t,
        Err(e) => {
            errln!("SELFCHECK FAIL: trace parse: {}", e);
            return 1;
        }
    };
    if roundtrip != trace {
        errln!("SELFCHECK FAIL: trace roundtrip mismatch");
        return 1;
    }
    outln!("SELFCHECK OK");
    outln!("version: {}", VERSION);
    outln!("spec_hash: {}", spec.spec_hash());
    outln!("trace_head: {}", trace.head());
    0
}

fn cmd_spec(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", SPEC_HELP);
        return 0;
    }
    if args.is_empty() {
        errln!("usage: enxio spec <validate|show|diff|quota> <file>");
        return 2;
    }
    let sub = args[0].as_str();
    let pos = positionals(&args[1..], &[]);
    let json_out = args[1..].iter().any(|a| a == "--json");
    if sub == "quota" {
        if pos.is_empty() {
            errln!("error: spec quota requires at least one spec or fleet file");
            return 2;
        }
        let mut specs: Vec<VpsSpec> = Vec::new();
        for path in &pos {
            let value = match read_json(path) {
                Ok(v) => v,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            match parse_specs(&value) {
                Ok(mut parsed) => {
                    let mut errors = Vec::new();
                    for s in &parsed {
                        errors.extend(s.validate().into_iter().map(|e| format!("{}: {}", path, e)));
                    }
                    if !errors.is_empty() {
                        for e in &errors {
                            errln!("ERROR: {}", e);
                        }
                        return 1;
                    }
                    specs.append(&mut parsed);
                }
                Err(e) => {
                    errln!("error: {}: {}", path, e);
                    return 1;
                }
            }
        }
        let quota = fleet_quota(&specs);
        if json_out {
            outln!("{}", json::stringify(&quota.to_json()));
        } else {
            print!("{}", quota.render());
        }
        return 0;
    }
    if sub == "diff" {
        if pos.len() < 2 {
            errln!("error: spec diff requires <from> <to>");
            return 2;
        }
        let load = |path: &str| -> Result<VpsSpec, String> {
            let value = read_json(path)?;
            VpsSpec::from_json(&value)
        };
        let a = match load(&pos[0]) {
            Ok(s) => s,
            Err(e) => {
                errln!("error: {}", e);
                return 1;
            }
        };
        let b = match load(&pos[1]) {
            Ok(s) => s,
            Err(e) => {
                errln!("error: {}", e);
                return 1;
            }
        };
        let mut errors = a.validate();
        errors.extend(b.validate());
        if !errors.is_empty() {
            for e in &errors {
                errln!("ERROR: {}", e);
            }
            return 1;
        }
        let diff = diff_specs(&a, &b);
        if json_out {
            outln!("{}", json::stringify(&diff.to_json()));
        } else {
            print!("{}", diff.render());
        }
        return 0;
    }
    let file = match pos.first() {
        Some(f) => f.clone(),
        None => {
            errln!("error: missing spec file");
            return 2;
        }
    };
    let value = match read_json(&file) {
        Ok(v) => v,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    if sub == "validate" {
        let specs = match parse_specs(&value) {
            Ok(s) => s,
            Err(e) => {
                errln!("error: {}: {}", file, e);
                return 1;
            }
        };
        let mut errors: Vec<String> = Vec::new();
        for sp in &specs {
            errors.extend(sp.validate().into_iter().map(|e| format!("{}: {}", file, e)));
        }
        if !errors.is_empty() {
            for e in &errors {
                errln!("ERROR: {}", e);
            }
            return 1;
        }
        if json_out {
            let items: Vec<Value> = specs
                .iter()
                .map(|sp| {
                    Value::obj(vec![
                        ("name", Value::Str(sp.name.clone())),
                        ("os", Value::Str(sp.os.as_string())),
                        ("spec_hash", Value::Str(sp.spec_hash())),
                    ])
                })
                .collect();
            outln!(
                "{}",
                json::stringify(&Value::obj(vec![
                    ("claim_class", Value::Str("SIMULATION".to_string())),
                    ("spec_count", Value::Int(specs.len() as i64)),
                    ("specs", Value::Arr(items)),
                    ("valid", Value::Bool(true)),
                ]))
            );
            return 0;
        }
        let is_fleet = value.as_arr().is_some() || value.get("specs").is_some();
        outln!("SPEC OK");
        if !is_fleet && specs.len() == 1 {
            let spec = &specs[0];
            outln!("name: {}", spec.name);
            outln!("claim: {} (virtual quota; no physical capacity claimed)", spec.claim_class());
            outln!("spec_hash: {}", spec.spec_hash());
        } else {
            outln!("specs: {}", specs.len());
            for sp in &specs {
                outln!(
                    "spec: {} os={} spec_hash={}",
                    sp.name,
                    sp.os.as_string(),
                    sp.spec_hash()
                );
            }
            outln!("claim: {} (virtual quota; no physical capacity claimed)", specs[0].claim_class());
        }
        return 0;
    }
    let is_fleet_manifest = value.as_arr().is_some() || value.get("specs").is_some();
    if is_fleet_manifest {
        errln!(
            "error: {}: spec {} expects a single spec file (hint: fleet manifests are supported by spec validate, spec quota, and audit)",
            file, sub
        );
        return 1;
    }
    let spec = match VpsSpec::from_json(&value) {
        Ok(s) => s,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    match sub {
        "show" => {
            let errors = spec.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            if json_out {
                outln!("{}", json::stringify(&spec.to_json()));
            } else {
                print!("{}", spec.render());
            }
            0
        }
        "plan" => {
            let errors = spec.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            let plan = plan_spec(&spec);
            if json_out {
                outln!("{}", json::stringify(&plan.to_json()));
            } else {
                print!("{}", plan.render());
            }
            0
        }
        other => {
            errln!("error: unknown spec subcommand {:?}", other);
            2
        }
    }
}

fn cmd_capsule(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", CAPSULE_HELP);
        return 0;
    }
    if args.is_empty() {
        errln!("usage: enxio capsule <plan|materialize|verify|run|capabilities> [args]");
        return 2;
    }
    let sub = args[0].as_str();
    if sub == "capabilities" {
        let json_out = args.iter().any(|a| a == "--json");
        let caps = probe_capabilities();
        if json_out {
            outln!("{}", json::stringify(&caps.to_json()));
        } else {
            print!("{}", caps.render());
        }
        return 0;
    }
    if sub == "run" {
        return cmd_capsule_run(&args[1..]);
    }
    if sub == "verify" {
        let rest = &args[1..];
        let json_out = rest.iter().any(|a| a == "--json");
        let pos = positionals(rest, &[]);
        let dir = match pos.first() {
            Some(d) => d.clone(),
            None => {
                errln!("error: capsule verify requires <capsule-dir>");
                return 2;
            }
        };
        return match verify_materialized(Path::new(&dir)) {
            Ok(v) => {
                if json_out {
                    outln!("{}", json::stringify(&v.to_json()));
                } else {
                    print!("{}", v.render(&dir));
                }
                0
            }
            Err(e) => {
                errln!("error: {}", e);
                1
            }
        };
    }
    let pos = positionals(&args[1..], &["--check", "--check-port", "--root"]);
    let file = match pos.first() {
        Some(f) => f.clone(),
        None => {
            errln!("error: missing capsule file");
            return 2;
        }
    };
    let value = match read_json(&file) {
        Ok(v) => v,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    let spec = match CapsuleSpec::from_json(&value) {
        Ok(s) => s,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    let errors = spec.validate();
    if !errors.is_empty() {
        for e in &errors {
            errln!("ERROR: {}", e);
        }
        return 1;
    }
    match sub {
        "plan" => {
            let json_out = args.iter().any(|a| a == "--json");
            let mut checks: Vec<(String, bool)> = Vec::new();
            let hosts = flag_values(&args[1..], "--check");
            for host in &hosts {
                let allowed = spec.network_allowed(host);
                checks.push((format!("host:{}", host), allowed));
            }
            let mut port_results: Vec<(u16, bool)> = Vec::new();
            for port_raw in flag_values(&args[1..], "--check-port") {
                let port: u16 = match port_raw.parse() {
                    Ok(p) if p > 0 => p,
                    _ => {
                        errln!("error: invalid --check-port value {:?}", port_raw);
                        return 2;
                    }
                };
                let allowed = spec.port_allowed(port);
                checks.push((format!("port:{}", port), allowed));
                port_results.push((port, allowed));
            }
            if json_out {
                outln!("{}", json::stringify(&capsule_plan_json(&spec, &checks)));
                return 0;
            }
            outln!("CAPSULE OK");
            outln!("id: {}", spec.id);
            outln!("fingerprint: {}", spec.fingerprint());
            outln!("network_policy: default-deny, allowlist={}", spec.allowlist.join(","));
            outln!("egress_ports: {:?}", spec.egress_ports);
            outln!("limits: memory_mb={} disk_mb={} cpu_permille={}", spec.max_memory_mb, spec.max_disk_mb, spec.cpu_quota_permille);
            outln!("isolation: {}", enxio_capsule::ISOLATION_CLASS);
            for host in &hosts {
                let allowed = spec.network_allowed(host);
                outln!("check {}: {}", host, if allowed { "ALLOW" } else { "DENY" });
            }
            for (port, allowed) in port_results {
                outln!("check-port {}: {}", port, if allowed { "ALLOW" } else { "DENY" });
            }
            let plan = capsule_plan_json(&spec, &checks);
            if let Some(hash) = plan.get("policy_hash").and_then(|x| x.as_str()) {
                outln!("policy_hash: {}", hash);
            }
            0
        }
        "materialize" => {
            let root = match flag_value(&args[1..], "--root") {
                Some(r) => PathBuf::from(r),
                None => {
                    errln!("error: materialize requires --root <dir>");
                    return 2;
                }
            };
            match materialize(&spec, &root) {
                Ok(inst) => {
                    outln!("CAPSULE MATERIALIZED");
                    outln!("fingerprint: {}", inst.fingerprint);
                    outln!("root: {}", inst.root.display());
                    outln!("policy: {}", inst.policy_path.display());
                    outln!("audit: {}", inst.audit_path.display());
                    outln!("audit_hash: {}", inst.audit_hash);
                    0
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            }
        }
        other => {
            errln!("error: unknown capsule subcommand {:?}", other);
            2
        }
    }
}

fn cmd_capsule_run(rest: &[String]) -> i32 {
    let sep = match rest.iter().position(|a| a == "--") {
        Some(i) => i,
        None => {
            errln!("error: capsule run requires <capsule-dir> [--net-none] -- <command> [args...]");
            return 2;
        }
    };
    let before = &rest[..sep];
    let after = &rest[sep + 1..];
    let mut net_none = false;
    let mut dir: Option<String> = None;
    for a in before {
        if a == "--net-none" {
            net_none = true;
        } else if a.starts_with("--") {
            errln!("error: unknown capsule run flag {:?} (supported: --net-none)", a);
            return 2;
        } else if dir.is_none() {
            dir = Some(a.clone());
        }
    }
    let dir = match dir {
        Some(d) => d,
        None => {
            errln!("error: capsule run requires <capsule-dir> before --");
            return 2;
        }
    };
    if after.is_empty() {
        errln!("error: capsule run requires a command after --");
        return 2;
    }
    let program = after[0].clone();
    let cargs: Vec<String> = after[1..].to_vec();
    match run_in_capsule_with(Path::new(&dir), &program, &cargs, net_none) {
        Ok((run, code)) => {
            outln!("CAPSULE RUN");
            outln!("root: {}", dir);
            outln!("id: {}", run.spec_id);
            outln!("fingerprint: {}", run.fingerprint);
            outln!("program: {}", run.program);
            outln!("cwd: {}", run.work_dir.display());
            outln!("env: scrubbed (PATH/HOME/TMPDIR + ENXIO_CAPSULE only)");
            outln!("isolation: {}", run.isolation);
            outln!("network_isolation: {}", run.network_isolation);
            outln!("exit_code: {}", code);
            outln!("audit: OK records={} head={}", run.audit_records, run.audit_head);
            if net_none {
                outln!("reality: LOCAL EXECUTION (directory+scrubbed env; user+net namespace; no cgroup/mount/pid isolation)");
            } else {
                outln!("reality: LOCAL EXECUTION (directory+scrubbed env; no kernel namespace isolation)");
            }
            code
        }
        Err(e) => {
            errln!("error: {}", e);
            1
        }
    }
}

fn load_inventory(file: &str) -> Result<Inventory, String> {
    let value = read_json(file)?;
    Inventory::from_json(&value)
}

fn cmd_router(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", ROUTER_HELP);
        return 0;
    }
    if args.is_empty() {
        errln!("usage: enxio router <verify|plan|simulate|merge|split|reconfigure|attest|check-attestation|diff|rollback> ...");
        return 2;
    }
    let sub = args[0].as_str();
    let rest = &args[1..];
    match sub {
        "verify" | "plan" => {
            let pos = positionals(rest, &[]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    errln!("error: missing inventory manifest");
                    return 2;
                }
            };
            let inv = match load_inventory(&file) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            if sub == "verify" {
                outln!("ROUTER OK");
                outln!("nodes: {}", inv.nodes.len());
                outln!("attestation: {}", inv.attestation());
                outln!("network_probe: none (no connections performed)");
                return 0;
            }
            if rest.iter().any(|a| a == "--json") {
                outln!("{}", json::stringify(&inv.plan_json()));
                return 0;
            }
            outln!("ROUTER PLAN");
            outln!("attestation: {}", inv.attestation());
            outln!("network_probe: none (plan is descriptive, executed=false)");
            for step in inv.connection_plan() {
                outln!(
                    "connect: node={} {}://{}@{}:{} auth_ref={} executed={}",
                    step.node_id, step.protocol, step.user, step.host, step.port, step.auth_ref, step.executed
                );
            }
            for h in inv.health_report() {
                outln!(
                    "health: node={} status={} score={} reality={}",
                    h.node_id, h.status, h.health_score, h.reality
                );
            }
            0
        }
        "simulate" => {
            let pos = positionals(rest, &[]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    errln!("error: missing inventory manifest");
                    return 2;
                }
            };
            let inv = match load_inventory(&file) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            if rest.iter().any(|a| a == "--json") {
                outln!("{}", json::stringify(&inv.simulation_json()));
                return 0;
            }
            let reports = inv.simulate();
            let connects = reports.iter().filter(|r| r.outcome == "would-connect").count();
            outln!("ROUTER SIMULATE");
            outln!("connector: mock-loopback");
            outln!("attestation: {}", inv.attestation());
            outln!("executed: false (mock connector; no network activity)");
            for r in &reports {
                outln!("simulate: node={} outcome={} executed=false", r.node_id, r.outcome);
                outln!("detail: {}", r.detail);
            }
            outln!("simulated_connects: {}", connects);
            outln!("reality: SIMULATION (mock connector; no network activity)");
            outln!("simulation_hash: {}", inv.simulation_hash());
            0
        }
        "merge" => {
            let pos = positionals(rest, &["--out", "--trace"]);
            if pos.len() < 2 {
                errln!("error: merge requires two inventory files");
                return 2;
            }
            let out = match flag_value(rest, "--out") {
                Some(o) => o,
                None => {
                    errln!("error: merge requires --out <file>");
                    return 2;
                }
            };
            let trace_target = flag_value(rest, "--trace");
            if rest.iter().any(|a| a == "--trace") && trace_target.is_none() {
                errln!("error: --trace requires a file path");
                return 2;
            }
            let a = match load_inventory(&pos[0]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let b = match load_inventory(&pos[1]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            if let Some(tp) = &trace_target {
                if let Err(e) = validate_trace_target(tp) {
                    errln!("error: {} (nothing written)", e);
                    return 1;
                }
            }
            match Inventory::merge(&a, &b) {
                Ok(merged) => match fs::write(&out, format!("{}\n", merged.canonical_json())) {
                    Ok(_) => {
                        outln!("ROUTER MERGED");
                        outln!("nodes: {}", merged.nodes.len());
                        outln!("attestation: {}", merged.attestation());
                        outln!("out: {}", out);
                        if let Some(tp) = &trace_target {
                            let diff = a.diff(&merged);
                            match append_provenance(tp, "merge", &diff.diff_hash) {
                                Ok((seq, head)) => {
                                    outln!("diff_hash: {}", diff.diff_hash);
                                    outln!("trace: {} seq={} head={}", tp, seq, head);
                                }
                                Err(e) => {
                                    errln!("error: {}", e);
                                    return 1;
                                }
                            }
                        }
                        0
                    }
                    Err(e) => {
                        errln!("error: write {}: {}", out, e);
                        1
                    }
                },
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            }
        }
        "split" => {
            let pos = positionals(rest, &["--tag", "--out-dir", "--trace"]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    errln!("error: split requires inventory file");
                    return 2;
                }
            };
            let tag = match flag_value(rest, "--tag") {
                Some(t) => t,
                None => {
                    errln!("error: split requires --tag <tag>");
                    return 2;
                }
            };
            let trace_target = flag_value(rest, "--trace");
            if rest.iter().any(|a| a == "--trace") && trace_target.is_none() {
                errln!("error: --trace requires a file path");
                return 2;
            }
            let out_dir = match flag_value(rest, "--out-dir") {
                Some(d) => PathBuf::from(d),
                None => {
                    errln!("error: split requires --out-dir <dir>");
                    return 2;
                }
            };
            let inv = match load_inventory(&file) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            if let Some(tp) = &trace_target {
                if let Err(e) = validate_trace_target(tp) {
                    errln!("error: {} (nothing written)", e);
                    return 1;
                }
            }
            if let Err(e) = fs::create_dir_all(&out_dir) {
                errln!("error: create {}: {}", out_dir.display(), e);
                return 1;
            }
            let (selected, rest_inv) = inv.split_by_tag(&tag);
            let sel_path = out_dir.join("selected.json");
            let rest_path = out_dir.join("rest.json");
            if let Err(e) = fs::write(&sel_path, format!("{}\n", selected.canonical_json())) {
                errln!("error: write: {}", e);
                return 1;
            }
            if let Err(e) = fs::write(&rest_path, format!("{}\n", rest_inv.canonical_json())) {
                errln!("error: write: {}", e);
                return 1;
            }
            outln!("ROUTER SPLIT tag={}", tag);
            outln!("selected: {} nodes attestation={} file={}", selected.nodes.len(), selected.attestation(), sel_path.display());
            outln!("rest: {} nodes attestation={} file={}", rest_inv.nodes.len(), rest_inv.attestation(), rest_path.display());
            if let Some(tp) = &trace_target {
                let diff = inv.diff(&selected);
                match append_provenance(tp, "split", &diff.diff_hash) {
                    Ok((seq, head)) => {
                        outln!("diff_hash: {}", diff.diff_hash);
                        outln!("trace: {} seq={} head={}", tp, seq, head);
                    }
                    Err(e) => {
                        errln!("error: {}", e);
                        return 1;
                    }
                }
            }
            0
        }
        "attest" => {
            let pos = positionals(rest, &["--out", "--nonce"]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    errln!("error: attest requires an inventory manifest");
                    return 2;
                }
            };
            let nonce = flag_value(rest, "--nonce");
            if let Some(n) = &nonce {
                if n.trim().is_empty() || n.len() > 128 || n.chars().any(|c| c.is_whitespace() || c.is_control()) {
                    errln!("error: --nonce must be 1..=128 chars without whitespace or control characters (hint: use a hex or slug string)");
                    return 2;
                }
            }
            let inv = match load_inventory(&file) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            let rec = attest_inventory(&inv, nonce.as_deref());
            let mut out_path = None;
            if let Some(out) = flag_value(rest, "--out") {
                if let Err(e) = fs::write(&out, format!("{}\n", json::stringify(&rec.to_json()))) {
                    errln!("error: write {}: {}", out, e);
                    return 1;
                }
                out_path = Some(out);
            }
            outln!("ROUTER ATTESTATION");
            outln!("attestation: {}", rec.attestation);
            outln!("challenge: {}", rec.challenge);
            outln!("response: {}", rec.response);
            outln!("nodes: {}", rec.node_count);
            outln!("opt_in_nodes: {}", rec.opt_in_nodes);
            outln!("reality: {} (manifest integrity record; no network probe performed)", rec.reality);
            if let Some(out) = out_path {
                outln!("out: {}", out);
            }
            0
        }
        "check-attestation" => {
            let pos = positionals(rest, &[]);
            if pos.len() < 2 {
                errln!("error: check-attestation requires <manifest> <record.json>");
                return 2;
            }
            let inv = match load_inventory(&pos[0]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            let value = match read_json(&pos[1]) {
                Ok(v) => v,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let rec = match AttestationRecord::from_json(&value) {
                Ok(r) => r,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            match verify_attestation(&inv, &rec) {
                Ok(_) => {
                    outln!("ATTESTATION OK");
                    outln!("attestation: {}", rec.attestation);
                    outln!("challenge: {}", rec.challenge);
                    outln!("response: {}", rec.response);
                    outln!("nodes: {}", rec.node_count);
                    outln!("opt_in_nodes: {}", rec.opt_in_nodes);
                    0
                }
                Err(e) => {
                    errln!("ATTESTATION INVALID: {}", e);
                    1
                }
            }
        }
        "diff" => {
            let pos = positionals(rest, &[]);
            if pos.len() < 2 {
                errln!("error: diff requires <from> <to>");
                return 2;
            }
            let from = match load_inventory(&pos[0]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let to = match load_inventory(&pos[1]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            for inv in [&from, &to] {
                let errors = inv.validate();
                if !errors.is_empty() {
                    for e in &errors {
                        errln!("ERROR: {}", e);
                    }
                    return 1;
                }
            }
            let diff = from.diff(&to);
            if rest.iter().any(|a| a == "--json") {
                outln!("{}", json::stringify(&diff.to_json()));
                return 0;
            }
            outln!("ROUTER DIFF");
            outln!("from_attestation: {}", diff.from_attestation);
            outln!("to_attestation: {}", diff.to_attestation);
            outln!("added: {}", diff.added.len());
            outln!("removed: {}", diff.removed.len());
            outln!("changed: {}", diff.changed.len());
            for id in &diff.added {
                outln!("add: node={}", id);
            }
            for id in &diff.removed {
                outln!("remove: node={}", id);
            }
            for c in &diff.changed {
                outln!(
                    "change: node={} field={} before={} after={}",
                    c.id, c.field, c.before, c.after
                );
            }
            outln!("diff_hash: {}", diff.diff_hash);
            0
        }
        "rollback" => {
            let pos = positionals(rest, &["--out", "--trace"]);
            if pos.len() < 2 {
                errln!("error: rollback requires <from> <to> --out <ops.json>");
                return 2;
            }
            let out = match flag_value(rest, "--out") {
                Some(o) => o,
                None => {
                    errln!("error: rollback requires --out <ops.json>");
                    return 2;
                }
            };
            let trace_target = flag_value(rest, "--trace");
            if rest.iter().any(|a| a == "--trace") && trace_target.is_none() {
                errln!("error: --trace requires a file path");
                return 2;
            }
            let from = match load_inventory(&pos[0]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let to = match load_inventory(&pos[1]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            for inv in [&from, &to] {
                let errors = inv.validate();
                if !errors.is_empty() {
                    for e in &errors {
                        errln!("ERROR: {}", e);
                    }
                    return 1;
                }
            }
            let ops = Inventory::rollback_ops(&from, &to);
            let restored = match to.reconfigure(&ops) {
                Ok(r) => r,
                Err(e) => {
                    errln!("error: rollback manifest failed self-check: {}", e);
                    return 1;
                }
            };
            if restored.attestation() != from.attestation() {
                errln!("error: rollback manifest does not reproduce the target inventory (hint: report this as a bug with both manifests)");
                return 1;
            }
            if let Some(tp) = &trace_target {
                if let Err(e) = validate_trace_target(tp) {
                    errln!("error: {} (nothing written)", e);
                    return 1;
                }
            }
            let doc = Value::obj(vec![(
                "ops",
                Value::Arr(ops.iter().map(|o| o.to_json()).collect()),
            )]);
            if let Err(e) = fs::write(&out, format!("{}\n", json::stringify(&doc))) {
                errln!("error: write {}: {}", out, e);
                return 1;
            }
            outln!("ROUTER ROLLBACK MANIFEST");
            outln!("from_attestation: {}", from.attestation());
            outln!("to_attestation: {}", to.attestation());
            outln!("ops: {}", ops.len());
            outln!("verified: true (ops re-applied to <to> reproduce <from>)");
            outln!("out: {}", out);
            if let Some(tp) = &trace_target {
                let diff = to.diff(&from);
                match append_provenance(tp, "rollback", &diff.diff_hash) {
                    Ok((seq, head)) => {
                        outln!("diff_hash: {}", diff.diff_hash);
                        outln!("trace: {} seq={} head={}", tp, seq, head);
                    }
                    Err(e) => {
                        errln!("error: {}", e);
                        return 1;
                    }
                }
            }
            0
        }
        "reconfigure" => {
            let pos = positionals(rest, &["--out", "--trace"]);
            if pos.len() < 2 {
                errln!("error: reconfigure requires <manifest> <ops.json>");
                return 2;
            }
            let dry_run = rest.iter().any(|a| a == "--dry-run");
            let out = flag_value(rest, "--out");
            let trace_target = flag_value(rest, "--trace");
            if rest.iter().any(|a| a == "--trace") && trace_target.is_none() {
                errln!("error: --trace requires a file path");
                return 2;
            }
            if out.is_none() && !dry_run {
                errln!("error: reconfigure requires --out <file> (or --dry-run to preview)");
                return 2;
            }
            let inv = match load_inventory(&pos[0]) {
                Ok(i) => i,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    errln!("ERROR: {}", e);
                }
                return 1;
            }
            let ops_value = match read_json(&pos[1]) {
                Ok(v) => v,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let ops = match RouterOp::parse_ops(&ops_value) {
                Ok(o) => o,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            match inv.reconfigure(&ops) {
                Ok(changed) => {
                    if dry_run {
                        let diff = inv.diff(&changed);
                        outln!("ROUTER RECONFIGURE (dry-run)");
                        outln!("ops: {}", ops.len());
                        outln!("from_attestation: {}", diff.from_attestation);
                        outln!("to_attestation: {}", diff.to_attestation);
                        outln!("added: {}", diff.added.len());
                        outln!("removed: {}", diff.removed.len());
                        outln!("changed: {}", diff.changed.len());
                        for id in &diff.added {
                            outln!("add: node={}", id);
                        }
                        for id in &diff.removed {
                            outln!("remove: node={}", id);
                        }
                        for c in &diff.changed {
                            outln!(
                                "change: node={} field={} before={} after={}",
                                c.id, c.field, c.before, c.after
                            );
                        }
                        outln!("diff_hash: {}", diff.diff_hash);
                        outln!("wrote: false");
                        if trace_target.is_some() {
                            outln!("trace: skipped (dry-run)");
                        }
                        return 0;
                    }
                    if let Some(tp) = &trace_target {
                        if let Err(e) = validate_trace_target(tp) {
                            errln!("error: {} (nothing written)", e);
                            return 1;
                        }
                    }
                    let out = out.unwrap();
                    match fs::write(&out, format!("{}\n", changed.canonical_json())) {
                        Ok(_) => {
                            outln!("ROUTER RECONFIGURED");
                            outln!("ops: {}", ops.len());
                            outln!("nodes: {}", changed.nodes.len());
                            outln!("attestation: {}", changed.attestation());
                            outln!("out: {}", out);
                            if let Some(tp) = &trace_target {
                                let diff = inv.diff(&changed);
                                match append_provenance(tp, "reconfigure", &diff.diff_hash) {
                                    Ok((seq, head)) => {
                                        outln!("diff_hash: {}", diff.diff_hash);
                                        outln!("trace: {} seq={} head={}", tp, seq, head);
                                    }
                                    Err(e) => {
                                        errln!("error: {}", e);
                                        return 1;
                                    }
                                }
                            }
                            0
                        }
                        Err(e) => {
                            errln!("error: write {}: {}", out, e);
                            1
                        }
                    }
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            }
        }
        other => {
            errln!("error: unknown router subcommand {:?}", other);
            2
        }
    }
}

fn validate_trace_target(trace_path: &str) -> Result<(), String> {
    if !Path::new(trace_path).exists() {
        return Ok(());
    }
    let text = fs::read_to_string(trace_path)
        .map_err(|e| format!("read {}: {}", trace_path, e))?;
    let trace = ProofTrace::from_text(&text)
        .map_err(|e| format!("trace {}: {}", trace_path, e))?;
    trace
        .verify()
        .map_err(|e| format!("trace {} is invalid: {} (hint: fix or use a new trace file)", trace_path, e))
}

fn append_provenance(trace_path: &str, kind: &str, payload: &str) -> Result<(usize, String), String> {
    let mut trace = if Path::new(trace_path).exists() {
        let text = fs::read_to_string(trace_path)
            .map_err(|e| format!("read {}: {}", trace_path, e))?;
        ProofTrace::from_text(&text).map_err(|e| format!("trace {}: {}", trace_path, e))?
    } else {
        ProofTrace::new()
    };
    trace
        .verify()
        .map_err(|e| format!("trace {} is invalid: {}", trace_path, e))?;
    let hash = trace.append(kind, payload);
    let tmp = format!("{}.tmp", trace_path);
    fs::write(&tmp, trace.to_text())
        .and_then(|_| fs::rename(&tmp, trace_path))
        .map_err(|e| format!("write {}: {}", trace_path, e))?;
    Ok((trace.records.len(), hash))
}

fn load_trace(file: &str) -> Result<ProofTrace, i32> {
    let text = match fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            errln!("error: read {}: {}", file, e);
            return Err(1);
        }
    };
    ProofTrace::from_text(&text).map_err(|e| {
        errln!("error: {}", e);
        1
    })
}

fn cmd_trace(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", TRACE_HELP);
        return 0;
    }
    if args.is_empty() {
        errln!("usage: enxio trace <verify|export|append> <file> ...");
        return 2;
    }
    match args[0].as_str() {
        "verify" => {
            let pos = positionals(&args[1..], &[]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    errln!("error: missing trace file");
                    return 2;
                }
            };
            let trace = match load_trace(&file) {
                Ok(t) => t,
                Err(code) => return code,
            };
            match trace.verify() {
                Ok(_) => {
                    outln!("TRACE OK");
                    outln!("records: {}", trace.records.len());
                    outln!("head: {}", trace.head());
                    0
                }
                Err(e) => {
                    errln!("TRACE INVALID: {}", e);
                    1
                }
            }
        }
        "export" => {
            let pos = positionals(&args[1..], &["--json"]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    errln!("error: missing trace file");
                    return 2;
                }
            };
            let trace = match load_trace(&file) {
                Ok(t) => t,
                Err(code) => return code,
            };
            let doc = trace.to_json();
            let valid = matches!(doc.get("valid"), Some(json::Value::Bool(true)));
            if args.iter().any(|a| a == "--json") {
                outln!("{}", json::stringify(&doc));
                return if valid { 0 } else { 1 };
            }
            outln!("TRACE EXPORT");
            outln!("records: {}", trace.records.len());
            outln!("head: {}", trace.head());
            outln!("valid: {}", valid);
            outln!(
                "export_hash: {}",
                doc.get("export_hash")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
            );
            if valid {
                0
            } else {
                1
            }
        }
        "append" => {
            let pos = positionals(&args[1..], &["--kind", "--payload"]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    errln!("error: missing trace file");
                    return 2;
                }
            };
            let kind = match flag_value(&args[1..], "--kind") {
                Some(k) => k,
                None => {
                    errln!("error: missing --kind <kind>");
                    return 2;
                }
            };
            let payload = match flag_value(&args[1..], "--payload") {
                Some(p) => p,
                None => {
                    errln!("error: missing --payload <payload>");
                    return 2;
                }
            };
            let mut trace = if Path::new(&file).exists() {
                match load_trace(&file) {
                    Ok(t) => t,
                    Err(code) => return code,
                }
            } else {
                ProofTrace::new()
            };
            if let Err(e) = trace.verify() {
                errln!("TRACE INVALID: {} (append refused)", e);
                return 1;
            }
            let hash = trace.append(&kind, &payload);
            let tmp = format!("{}.tmp", file);
            if let Err(e) = fs::write(&tmp, trace.to_text()).and_then(|_| fs::rename(&tmp, &file)) {
                errln!("error: write {}: {}", file, e);
                return 1;
            }
            outln!("APPENDED");
            outln!("seq: {}", trace.records.len());
            outln!("kind: {}", kind);
            outln!("head: {}", hash);
            0
        }
        other => {
            errln!(
                "error: unknown trace subcommand {:?} (expected verify|export|append)",
                other
            );
            2
        }
    }
}

/// Canonical audit report body shared by `enxio audit` and `enxio-app`.
/// `trace` is `Some((records, head))` only when a proof trace is present and valid.
pub fn audit_body(specs: &[VpsSpec], inv: &Inventory, trace: Option<(usize, String)>) -> Value {
    let quota = fleet_quota(specs);
    let first = &specs[0];
    let active = inv.nodes.iter().filter(|n| n.status == "active").count();
    let idle = inv.nodes.iter().filter(|n| n.status == "idle").count();
    let retired = inv.nodes.iter().filter(|n| n.status == "retired").count();
    let opt_in = inv.nodes.iter().filter(|n| n.consent.opt_in).count();
    let attestation = inv.attestation();
    let (trace_present, trace_records, trace_head, trace_valid) = match trace {
        Some((records, head)) => (true, records, head, true),
        None => (false, 0, String::new(), false),
    };
    Value::obj(vec![
        ("fleet_hash", Value::Str(quota.fleet_hash.clone())),
        ("inventory_attestation", Value::Str(attestation)),
        ("inventory_nodes", Value::Int(inv.nodes.len() as i64)),
        ("inventory_opt_in", Value::Int(opt_in as i64)),
        ("inventory_status", Value::obj(vec![
            ("active", Value::Int(active as i64)),
            ("idle", Value::Int(idle as i64)),
            ("retired", Value::Int(retired as i64)),
        ])),
        ("quota_over_target", Value::Bool(quota.over_target)),
        ("reality", Value::Str("SIMULATION".to_string())),
        ("spec_count", Value::Int(specs.len() as i64)),
        ("spec_hash", Value::Str(first.spec_hash())),
        ("spec_name", Value::Str(first.name.clone())),
        ("trace_head", Value::Str(trace_head)),
        ("trace_present", Value::Bool(trace_present)),
        ("trace_records", Value::Int(trace_records as i64)),
        ("trace_valid", Value::Bool(trace_valid)),
    ])
}

fn cmd_audit(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", AUDIT_HELP);
        return 0;
    }
    let state_dir = flag_value(args, "--state-dir");
    if args.iter().any(|a| a == "--state-dir") && state_dir.is_none() {
        errln!("error: --state-dir requires a directory path");
        return 2;
    }
    let trace_flag = flag_value(args, "--trace");
    if args.iter().any(|a| a == "--trace") && trace_flag.is_none() {
        errln!("error: --trace requires a file path");
        return 2;
    }
    let json_out = args.iter().any(|a| a == "--json");
    let pos = positionals(args, &["--trace", "--state-dir"]);
    let (spec_path, inv_path) = match &state_dir {
        Some(dir) => {
            if !pos.is_empty() {
                errln!("error: use either --state-dir <dir> or <spec.json> <inventory.json>, not both");
                return 2;
            }
            let d = Path::new(dir);
            if !d.is_dir() {
                errln!(
                    "error: state dir {} is missing or not a directory (hint: it must contain spec.json and inventory.json)",
                    dir
                );
                return 1;
            }
            (
                d.join("spec.json").to_string_lossy().to_string(),
                d.join("inventory.json").to_string_lossy().to_string(),
            )
        }
        None => {
            if pos.len() < 2 {
                errln!("error: audit requires <spec.json> <inventory.json> or --state-dir <dir>");
                return 2;
            }
            (pos[0].clone(), pos[1].clone())
        }
    };
    let trace_path = match trace_flag {
        Some(t) => Some(t),
        None => state_dir
            .as_ref()
            .map(|dir| Path::new(dir).join("daemon.trace").to_string_lossy().to_string())
            .filter(|p| Path::new(p).exists()),
    };
    let spec_value = match read_json(&spec_path) {
        Ok(v) => v,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    let specs = match parse_specs(&spec_value) {
        Ok(s) => s,
        Err(e) => {
            errln!("error: {}: {}", spec_path, e);
            return 1;
        }
    };
    let mut spec_errors: Vec<String> = Vec::new();
    for sp in &specs {
        spec_errors.extend(sp.validate().into_iter().map(|e| format!("{}: {}", spec_path, e)));
    }
    if !spec_errors.is_empty() {
        for e in &spec_errors {
            errln!("ERROR: {}", e);
        }
        return 1;
    }
    let inv = match load_inventory(&inv_path) {
        Ok(i) => i,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    let inv_errors = inv.validate();
    if !inv_errors.is_empty() {
        for e in &inv_errors {
            errln!("ERROR: {}", e);
        }
        return 1;
    }
    let quota = fleet_quota(&specs);
    let first = &specs[0];
    let active = inv.nodes.iter().filter(|n| n.status == "active").count();
    let idle = inv.nodes.iter().filter(|n| n.status == "idle").count();
    let retired = inv.nodes.iter().filter(|n| n.status == "retired").count();
    let opt_in = inv.nodes.iter().filter(|n| n.consent.opt_in).count();
    let attestation = inv.attestation();
    let (trace_records, trace_head, trace_valid) = match &trace_path {
        Some(path) => {
            let text = match fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => {
                    errln!("error: read {}: {} (hint: check the path and that the file exists)", path, e);
                    return 1;
                }
            };
            let trace = match ProofTrace::from_text(&text) {
                Ok(t) => t,
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            match trace.verify() {
                Ok(_) => (trace.records.len(), trace.head(), true),
                Err(e) => {
                    errln!("TRACE INVALID: {}", e);
                    return 1;
                }
            }
        }
        None => (0, String::new(), false),
    };
    let trace_present = trace_path.is_some();
    let trace_input = if trace_present {
        Some((trace_records, trace_head.clone()))
    } else {
        None
    };
    let body = audit_body(&specs, &inv, trace_input);
    let audit_hash = sha256_hex(json::stringify(&body).as_bytes());
    if json_out {
        let mut pairs = match body {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("audit_hash".to_string(), Value::Str(audit_hash.clone())));
        outln!("{}", json::stringify(&Value::Obj(pairs.into_iter().collect())));
        return 0;
    }
    outln!("AUDIT REPORT");
    if let Some(dir) = &state_dir {
        outln!("state_dir: {}", dir);
    }
    outln!("spec: {} ({} specs) os={} claim={}", first.name, specs.len(), first.os.as_string(), first.claim_class());
    outln!("spec_hash: {}", first.spec_hash());
    outln!("fleet_hash: {}", quota.fleet_hash);
    outln!("quota: disk={} GB ram={} GB vram={} GB nvme={} GB over_target={}", quota.quota.disk_gb, quota.quota.ram_gb, quota.quota.vram_gb, quota.quota.nvme_gb, quota.over_target);
    outln!("inventory: {} nodes (active={} idle={} retired={}) opt_in={}", inv.nodes.len(), active, idle, retired, opt_in);
    outln!("attestation: {}", attestation);
    match &trace_path {
        Some(path) => outln!("trace: OK records={} head={} file={}", trace_records, trace_head, path),
        None => outln!("trace: absent (pass --trace <file> to include the proof trace)"),
    }
    outln!("reality: SIMULATION (descriptive report; no network probe, no secrets)");
    outln!("audit_hash: {}", audit_hash);
    0
}

fn is_vault_handle(s: &str) -> bool {
    match s.strip_prefix("vault:") {
        Some(name) => {
            !name.is_empty()
                && name.len() <= 64
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == '.')
        }
        None => false,
    }
}

fn collect_vault_refs(v: &Value, uses: &mut BTreeMap<String, usize>, bad: &mut usize) {
    match v {
        Value::Str(s) => {
            if s.starts_with("vault:") {
                if is_vault_handle(s) {
                    *uses.entry(s.clone()).or_insert(0) += 1;
                } else {
                    *bad += 1;
                }
            }
        }
        Value::Arr(items) => {
            for it in items {
                collect_vault_refs(it, uses, bad);
            }
        }
        Value::Obj(map) => {
            for val in map.values() {
                collect_vault_refs(val, uses, bad);
            }
        }
        _ => {}
    }
}

fn cmd_vault(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", VAULT_HELP);
        return 0;
    }
    if args.is_empty() {
        errln!("usage: enxio vault <refs|init|check> ...");
        return 2;
    }
    match args[0].as_str() {
        "refs" => {}
        "init" => return cmd_vault_init(&args[1..]),
        "check" => return cmd_vault_check(&args[1..]),
        other => {
            errln!("error: unknown vault subcommand {:?} (expected refs|init|check)", other);
            return 2;
        }
    }
    let rest = &args[1..];
    let json_out = rest.iter().any(|a| a == "--json");
    let pos = positionals(rest, &[]);
    if pos.is_empty() {
        errln!("error: vault refs requires at least one JSON file");
        return 2;
    }
    let mut uses: BTreeMap<String, usize> = BTreeMap::new();
    for path in &pos {
        let value = match read_json(path) {
            Ok(v) => v,
            Err(e) => {
                errln!("error: {}", e);
                return 1;
            }
        };
        let mut bad = 0usize;
        collect_vault_refs(&value, &mut uses, &mut bad);
        if bad > 0 {
            errln!(
                "ERROR: {}: {} malformed vault reference(s) (hint: vault:<name> lowercase slug a-z0-9-_. up to 64 chars; never inline secrets)",
                path, bad
            );
            return 1;
        }
    }
    let refs_json: Vec<Value> = uses
        .iter()
        .map(|(name, count)| {
            Value::obj(vec![
                ("name", Value::Str(name.clone())),
                ("uses", Value::Int(*count as i64)),
            ])
        })
        .collect();
    let body = Value::obj(vec![
        ("files", Value::Int(pos.len() as i64)),
        ("reality", Value::Str("REFERENCE CHECK (only vault: handles; no secrets read or printed)".to_string())),
        ("refs", Value::Arr(refs_json)),
        ("refs_count", Value::Int(uses.len() as i64)),
    ]);
    let refs_hash = sha256_hex(json::stringify(&body).as_bytes());
    if json_out {
        let mut pairs = match body {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("refs_hash".to_string(), Value::Str(refs_hash.clone())));
        outln!("{}", json::stringify(&Value::Obj(pairs.into_iter().collect())));
        return 0;
    }
    outln!("VAULT REFS");
    outln!("files: {}", pos.len());
    outln!("refs: {}", uses.len());
    for (name, count) in &uses {
        outln!("ref: {} uses={}", name, count);
    }
    outln!("reality: REFERENCE CHECK (only vault: handles; no secrets read or printed)");
    outln!("refs_hash: {}", refs_hash);
    0
}

fn vault_permissions_label(path: &str) -> Result<String, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = fs::metadata(path).map_err(|e| format!("read {}: {}", path, e))?;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!(
                "vault file {} permissions too open ({:04o}; hint: chmod 600 {})",
                path, mode, path
            ));
        }
        Ok(format!("{:04o} ok (owner-only)", mode))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok("unchecked (non-Unix platform)".to_string())
    }
}

fn cmd_vault_init(args: &[String]) -> i32 {
    let pos = positionals(args, &[]);
    let path = match pos.first() {
        Some(p) => p.clone(),
        None => {
            errln!("error: vault init requires <vault.json>");
            return 2;
        }
    };
    if Path::new(&path).exists() {
        errln!(
            "error: vault file {} already exists (hint: refusing to overwrite an existing vault)",
            path
        );
        return 1;
    }
    if let Some(parent) = Path::new(&path).parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = fs::create_dir_all(parent) {
                errln!("error: create vault dir {}: {}", parent.display(), e);
                return 1;
            }
        }
    }
    let content = format!("{}\n", json::stringify(&Value::obj(vec![
        ("secrets", Value::obj(vec![])),
        ("version", Value::Int(1)),
    ])));
    #[cfg(unix)]
    let opened = {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .and_then(|mut f| f.write_all(content.as_bytes()))
    };
    #[cfg(not(unix))]
    let opened = {
        use std::io::Write;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| f.write_all(content.as_bytes()))
    };
    if let Err(e) = opened {
        errln!("error: write {}: {}", path, e);
        return 1;
    }
    let perms = vault_permissions_label(&path).unwrap_or_else(|_| "unchecked".to_string());
    if args.iter().any(|a| a == "--json") {
        outln!(
            "{}",
            json::stringify(&Value::obj(vec![
                ("entries", Value::Int(0)),
                ("path", Value::Str(path.clone())),
                ("permissions", Value::Str(perms)),
                ("reality", Value::Str("VAULT INITIALIZED (empty vault; add secrets manually)".to_string())),
                ("version", Value::Int(1)),
            ]))
        );
        return 0;
    }
    outln!("VAULT INITIALIZED");
    outln!("path: {}", path);
    outln!("version: 1");
    outln!("entries: 0");
    outln!("permissions: {}", perms);
    outln!("reality: VAULT INITIALIZED (empty vault; add secrets manually)");
    0
}

fn cmd_vault_check(args: &[String]) -> i32 {
    let json_out = args.iter().any(|a| a == "--json");
    let pos = positionals(args, &[]);
    if pos.len() < 2 {
        errln!("error: vault check requires <vault.json> <manifest.json>...");
        return 2;
    }
    let vault_path = &pos[0];
    let perms = match vault_permissions_label(vault_path) {
        Ok(p) => p,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    let value = match read_json(vault_path) {
        Ok(v) => v,
        Err(e) => {
            errln!("error: {}", e);
            return 1;
        }
    };
    if value.get("version").and_then(|x| x.as_u64()) != Some(1) {
        errln!(
            "error: {}: vault file must have integer version 1 (hint: run enxio vault init <vault.json>)",
            vault_path
        );
        return 1;
    }
    let secrets = match value.get("secrets").and_then(|x| x.as_obj()) {
        Some(m) => m,
        None => {
            errln!(
                "error: {}: vault file missing secrets object (hint: run enxio vault init <vault.json>)",
                vault_path
            );
            return 1;
        }
    };
    let mut handles: BTreeMap<String, bool> = BTreeMap::new();
    for (k, v) in secrets {
        let handle = format!("vault:{}", k);
        if !is_vault_handle(&handle) {
            errln!(
                "error: {}: invalid vault entry name (hint: lowercase slug a-z0-9-_. up to 64 chars)",
                vault_path
            );
            return 1;
        }
        match v.as_str() {
            Some(text) if !text.trim().is_empty() => {}
            _ => {
                errln!(
                    "error: {}: vault entry {:?} must be a non-empty string (hint: remove the empty entry)",
                    vault_path, handle
                );
                return 1;
            }
        }
        handles.insert(handle, false);
    }
    let mut required: BTreeMap<String, usize> = BTreeMap::new();
    for path in &pos[1..] {
        let v = match read_json(path) {
            Ok(v) => v,
            Err(e) => {
                errln!("error: {}", e);
                return 1;
            }
        };
        let mut bad = 0usize;
        collect_vault_refs(&v, &mut required, &mut bad);
        if bad > 0 {
            errln!(
                "ERROR: {}: {} malformed vault reference(s) (hint: vault:<name> lowercase slug a-z0-9-_. up to 64 chars; never inline secrets)",
                path, bad
            );
            return 1;
        }
    }
    let mut missing: Vec<String> = Vec::new();
    let mut present = 0usize;
    for name in required.keys() {
        if let Some(used) = handles.get_mut(name) {
            *used = true;
            present += 1;
        } else {
            missing.push(name.clone());
        }
    }
    if !missing.is_empty() {
        for m in &missing {
            errln!("MISSING: {} (hint: add it to the vault secrets map)", m);
        }
        return 1;
    }
    let unused = handles.values().filter(|used| !**used).count();
    let body = Value::obj(vec![
        ("files", Value::Int((pos.len() - 1) as i64)),
        ("missing", Value::Int(0)),
        ("present", Value::Int(present as i64)),
        ("reality", Value::Str("REFERENCE CHECK (vault values are never printed)".to_string())),
        ("required", Value::Int(required.len() as i64)),
        ("unused", Value::Int(unused as i64)),
    ]);
    let check_hash = sha256_hex(json::stringify(&body).as_bytes());
    if json_out {
        let mut pairs = match body {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("check_hash".to_string(), Value::Str(check_hash.clone())));
        outln!("{}", json::stringify(&Value::Obj(pairs.into_iter().collect())));
        return 0;
    }
    outln!("VAULT CHECK");
    outln!("vault: {}", vault_path);
    outln!("permissions: {}", perms);
    outln!("files: {}", pos.len() - 1);
    outln!("required: {}", required.len());
    outln!("present: {}", present);
    outln!("missing: 0");
    outln!("unused: {}", unused);
    outln!("reality: REFERENCE CHECK (vault values are never printed)");
    outln!("check_hash: {}", check_hash);
    0
}

fn cmd_doctor(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", DOCTOR_HELP);
        return 0;
    }
    let json_out = args.iter().any(|a| a == "--json");
    let dir = match flag_value(args, "--state-dir") {
        Some(d) => d,
        None => {
            if args.iter().any(|a| a == "--state-dir") {
                errln!("error: --state-dir requires a directory path");
                return 2;
            }
            ".enxio".to_string()
        }
    };
    let root = Path::new(&dir);
    let mut checks: Vec<(String, String, String)> = Vec::new();
    let mut specs_ok: Option<Vec<VpsSpec>> = None;
    let mut inv_ok: Option<Inventory> = None;
    let mut trace_ok: Option<(usize, String)> = None;
    if !root.is_dir() {
        checks.push((
            "state_dir".to_string(),
            "fail".to_string(),
            format!("{} not found (hint: pass --state-dir <dir> or start enxio-serverd)", dir),
        ));
    } else {
        let hb = root.join("heartbeat.json");
        if !hb.exists() {
            checks.push((
                "daemon".to_string(),
                "warn".to_string(),
                "no heartbeat.json (daemon not started for this state dir)".to_string(),
            ));
        } else {
            match fs::read_to_string(&hb).map_err(|e| e.to_string()).and_then(|t| json::parse(&t)) {
                Ok(v) => {
                    let status = v.get("status").and_then(|x| x.as_str()).unwrap_or("unknown");
                    let tick = v.get("tick").and_then(|x| x.as_u64()).unwrap_or(0);
                    checks.push((
                        "daemon".to_string(),
                        "ok".to_string(),
                        format!("status={} tick={}", status, tick),
                    ));
                }
                Err(e) => checks.push((
                    "daemon".to_string(),
                    "fail".to_string(),
                    format!("heartbeat.json unreadable: {}", e),
                )),
            }
        }
        let spec_path = root.join("spec.json");
        if !spec_path.exists() {
            checks.push((
                "spec".to_string(),
                "warn".to_string(),
                "no spec.json (copy a spec there to include vision 2)".to_string(),
            ));
        } else {
            let sp = spec_path.to_string_lossy().to_string();
            match read_json(&sp).and_then(|v| parse_specs(&v)) {
                Ok(specs) => {
                    let mut errors = Vec::new();
                    for spc in &specs {
                        errors.extend(spc.validate());
                    }
                    if errors.is_empty() {
                        let first = &specs[0];
                        checks.push((
                            "spec".to_string(),
                            "ok".to_string(),
                            format!("{} ({} specs) os={} claim={}", first.name, specs.len(), first.os.as_string(), first.claim_class()),
                        ));
                        specs_ok = Some(specs);
                    } else {
                        checks.push(("spec".to_string(), "fail".to_string(), errors[0].clone()));
                    }
                }
                Err(e) => checks.push(("spec".to_string(), "fail".to_string(), e)),
            }
        }
        let inv_path = root.join("inventory.json");
        if !inv_path.exists() {
            checks.push((
                "inventory".to_string(),
                "warn".to_string(),
                "no inventory.json (opt-in manifest required for vision 1)".to_string(),
            ));
        } else {
            let ip = inv_path.to_string_lossy().to_string();
            match load_inventory(&ip) {
                Ok(inv) => {
                    let errors = inv.validate();
                    if errors.is_empty() {
                        let opt_in = inv.nodes.iter().filter(|n| n.consent.opt_in).count();
                        checks.push((
                            "inventory".to_string(),
                            "ok".to_string(),
                            format!("{} nodes opt_in={}", inv.nodes.len(), opt_in),
                        ));
                        inv_ok = Some(inv);
                    } else {
                        checks.push(("inventory".to_string(), "fail".to_string(), errors[0].clone()));
                    }
                }
                Err(e) => checks.push(("inventory".to_string(), "fail".to_string(), e)),
            }
        }
        let trace_path = root.join("daemon.trace");
        let mut trace_failed = false;
        if !trace_path.exists() {
            checks.push((
                "trace".to_string(),
                "warn".to_string(),
                "no daemon.trace yet (run enxio-serverd --state-dir <dir>)".to_string(),
            ));
        } else {
            match fs::read_to_string(&trace_path) {
                Ok(text) => match ProofTrace::from_text(&text) {
                    Ok(t) => match t.verify() {
                        Ok(_) => {
                            let head = t.head();
                            checks.push((
                                "trace".to_string(),
                                "ok".to_string(),
                                format!("OK records={} head={}", t.records.len(), head),
                            ));
                            trace_ok = Some((t.records.len(), head));
                        }
                        Err(e) => {
                            checks.push(("trace".to_string(), "fail".to_string(), format!("INVALID ({})", e)));
                            trace_failed = true;
                        }
                    },
                    Err(e) => {
                        checks.push(("trace".to_string(), "fail".to_string(), format!("PARSE ERROR ({})", e)));
                        trace_failed = true;
                    }
                },
                Err(e) => {
                    checks.push(("trace".to_string(), "fail".to_string(), format!("unreadable: {}", e)));
                    trace_failed = true;
                }
            }
        }
        match (specs_ok, inv_ok) {
            (Some(specs), Some(inv)) if !trace_failed => {
                let body = audit_body(&specs, &inv, trace_ok);
                let hash = sha256_hex(json::stringify(&body).as_bytes());
                checks.push((
                    "audit".to_string(),
                    "ok".to_string(),
                    format!("audit_hash={}", hash),
                ));
            }
            (Some(_), Some(_)) => checks.push((
                "audit".to_string(),
                "warn".to_string(),
                "skipped (fix the trace check first)".to_string(),
            )),
            _ => checks.push((
                "audit".to_string(),
                "warn".to_string(),
                "skipped (spec/inventory not ready)".to_string(),
            )),
        }
    }
    let ok = checks.iter().filter(|c| c.1 == "ok").count();
    let warn = checks.iter().filter(|c| c.1 == "warn").count();
    let fail = checks.iter().filter(|c| c.1 == "fail").count();
    let items: Vec<Value> = checks
        .iter()
        .map(|(name, status, detail)| {
            Value::obj(vec![
                ("detail", Value::Str(detail.clone())),
                ("name", Value::Str(name.clone())),
                ("status", Value::Str(status.clone())),
            ])
        })
        .collect();
    let body = Value::obj(vec![
        ("checks", Value::Arr(items)),
        ("fails", Value::Int(fail as i64)),
        ("ok", Value::Int(ok as i64)),
        ("reality", Value::Str("DIAGNOSTIC (read-only; no network, no secrets)".to_string())),
        ("warns", Value::Int(warn as i64)),
    ]);
    let doctor_hash = sha256_hex(json::stringify(&body).as_bytes());
    if json_out {
        let mut pairs = match body {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("doctor_hash".to_string(), Value::Str(doctor_hash.clone())));
        outln!("{}", json::stringify(&Value::Obj(pairs.into_iter().collect())));
        return if fail == 0 { 0 } else { 1 };
    }
    outln!("ENXIO DOCTOR");
    outln!("state_dir: {}", dir);
    for (name, status, detail) in &checks {
        outln!("{}: {} ({})", status, name, detail);
    }
    outln!("summary: ok={} warn={} fail={}", ok, warn, fail);
    outln!("reality: DIAGNOSTIC (read-only; no network, no secrets)");
    outln!("doctor_hash: {}", doctor_hash);
    if fail == 0 {
        0
    } else {
        1
    }
}

fn cmd_bench(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", BENCH_HELP);
        return 0;
    }
    let count: usize = match flag_value(args, "--count") {
        Some(raw) => match raw.parse::<usize>() {
            Ok(n) if (1..=10_000).contains(&n) => n,
            _ => {
                errln!("error: --count must be an integer between 1 and 10000");
                return 2;
            }
        },
        None => 120,
    };
    let json_out = args.iter().any(|a| a == "--json");
    let started = Instant::now();
    let specs = bench_specs(count);
    let invalid: Vec<String> = specs
        .iter()
        .flat_map(|s| s.validate().into_iter().map(move |e| format!("{}: {}", s.name, e)))
        .collect();
    if !invalid.is_empty() {
        errln!("error: bench generated invalid specs: {}", invalid[0]);
        return 1;
    }
    let quota_a = fleet_quota(&specs);
    let quota_b = fleet_quota(&bench_specs(count));
    let inventory = bench_inventory(count);
    let inv_errors = inventory.validate();
    if !inv_errors.is_empty() {
        errln!("error: bench generated invalid inventory: {}", inv_errors[0]);
        return 1;
    }
    let attestation_a = inventory.attestation();
    let attestation_b = bench_inventory(count).attestation();
    let plan_steps = inventory.connection_plan().len();
    let health = inventory.health_report().len();
    let elapsed_ms = started.elapsed().as_millis() as i64;
    let deterministic = quota_a.fleet_hash == quota_b.fleet_hash
        && attestation_a == attestation_b
        && quota_a.spec_count == count
        && inventory.nodes.len() == count;
    let quota_hash = sha256_hex(json::stringify(&quota_a.to_json()).as_bytes());
    if json_out {
        let doc = Value::obj(vec![
            ("count", Value::Int(count as i64)),
            ("deterministic", Value::Bool(deterministic)),
            ("elapsed_ms", Value::Int(elapsed_ms)),
            ("fleet_hash", Value::Str(quota_a.fleet_hash.clone())),
            ("health_nodes", Value::Int(health as i64)),
            ("inventory_attestation", Value::Str(attestation_a)),
            ("plan_steps", Value::Int(plan_steps as i64)),
            ("quota_hash", Value::Str(quota_hash)),
            ("specs", Value::Int(specs.len() as i64)),
        ]);
        outln!("{}", json::stringify(&doc));
    } else {
        outln!("BENCH FLEET");
        outln!("specs: {}", specs.len());
        outln!("nodes: {}", inventory.nodes.len());
        outln!("fleet_hash: {}", quota_a.fleet_hash);
        outln!("quota_hash: {}", quota_hash);
        outln!("inventory_attestation: {}", attestation_a);
        outln!("plan_steps: {}", plan_steps);
        outln!("health_nodes: {}", health);
        outln!("deterministic: {}", deterministic);
        outln!("elapsed_ms: {}", elapsed_ms);
    }
    if deterministic {
        0
    } else {
        1
    }
}

fn cmd_daemon(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", DAEMON_HELP);
        return 0;
    }
    if args.is_empty() || args[0] != "status" {
        errln!("usage: enxio daemon status --state-dir <dir>");
        return 2;
    }
    let dir = flag_value(&args[1..], "--state-dir").unwrap_or_else(|| ".enxio".to_string());
    let hb_path = Path::new(&dir).join("heartbeat.json");
    if !hb_path.exists() {
        outln!("DAEMON STATUS: no heartbeat at {}", hb_path.display());
        return 0;
    }
    match fs::read_to_string(&hb_path).map_err(|e| e.to_string()).and_then(|t| json::parse(&t)) {
        Ok(v) => {
            outln!("DAEMON STATUS");
            outln!("heartbeat: {}", json::stringify(&v));
            let trace_path = Path::new(&dir).join("daemon.trace");
            if trace_path.exists() {
                let text = fs::read_to_string(&trace_path).unwrap_or_default();
                match ProofTrace::from_text(&text) {
                    Ok(t) => match t.verify() {
                        Ok(_) => outln!("trace: OK records={} head={}", t.records.len(), t.head()),
                        Err(e) => outln!("trace: INVALID ({})", e),
                    },
                    Err(e) => outln!("trace: PARSE ERROR ({})", e),
                }
            }
            0
        }
        Err(e) => {
            errln!("error: {}", e);
            1
        }
    }
}

pub fn run_serverd(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        outln!("usage: enxio-serverd [--state-dir <dir>] [--ticks <n>] [--interval-ms <n>]");
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        outln!("enxio-serverd {}", VERSION);
        return 0;
    }
    let state_dir = PathBuf::from(
        flag_value(args, "--state-dir").unwrap_or_else(|| ".enxio".to_string()),
    );
    let ticks: u64 = match flag_value(args, "--ticks") {
        Some(v) => match v.parse() {
            Ok(n) => n,
            Err(_) => {
                errln!("error: invalid --ticks value {:?}", v);
                return 2;
            }
        },
        None => 0,
    };
    let interval_ms: u64 = match flag_value(args, "--interval-ms") {
        Some(v) => match v.parse() {
            Ok(n) => n,
            Err(_) => {
                errln!("error: invalid --interval-ms value {:?}", v);
                return 2;
            }
        },
        None => 1000,
    };
    if let Err(e) = fs::create_dir_all(&state_dir) {
        errln!("error: create state dir {}: {}", state_dir.display(), e);
        return 1;
    }
    let inventory_path = state_dir.join("inventory.json");
    let spec_path = state_dir.join("spec.json");
    let trace_path = state_dir.join("daemon.trace");
    let hb_path = state_dir.join("heartbeat.json");
    outln!("enxio-serverd {} state={}", VERSION, state_dir.display());
    let mut tick: u64 = 0;
    loop {
        tick += 1;
        let inventory_hash = if inventory_path.exists() {
            match load_inventory(inventory_path.to_str().unwrap_or("inventory.json")) {
                Ok(inv) if inv.validate().is_empty() => inv.attestation(),
                _ => "invalid".to_string(),
            }
        } else {
            "absent".to_string()
        };
        let spec_hash = if spec_path.exists() {
            match fs::read_to_string(&spec_path)
                .map_err(|e| e.to_string())
                .and_then(|t| json::parse(&t))
                .and_then(|v| VpsSpec::from_json(&v))
            {
                Ok(spec) if spec.validate().is_empty() => spec.spec_hash(),
                _ => "invalid".to_string(),
            }
        } else {
            "absent".to_string()
        };
        let payload = format!(
            "tick={};inventory={};spec={}",
            tick, inventory_hash, spec_hash
        );
        let trace_head = match append_audit(&trace_path, "tick", &payload) {
            Ok((_, h)) => h,
            Err(e) => {
                errln!("error: audit: {}", e);
                return 1;
            }
        };
        let hb = Value::obj(vec![
            ("tick", Value::Int(tick as i64)),
            ("inventory_hash", Value::Str(inventory_hash)),
            ("spec_hash", Value::Str(spec_hash)),
            ("capsules", Value::Int(0)),
            ("status", Value::Str("ok".to_string())),
            ("trace_head", Value::Str(trace_head.clone())),
        ]);
        if let Err(e) = fs::write(&hb_path, format!("{}\n", json::stringify(&hb))) {
            errln!("error: write heartbeat: {}", e);
            return 1;
        }
        outln!(
            "enxio-serverd tick={} status=ok trace_head={}",
            tick, trace_head
        );
        if ticks > 0 && tick >= ticks {
            break;
        }
        if interval_ms > 0 {
            thread::sleep(Duration::from_millis(interval_ms));
        }
    }
    0
}

fn vm_home(args: &[String]) -> PathBuf {
    flag_value(args, "--home")
        .map(PathBuf::from)
        .unwrap_or_else(vm::default_home)
}

fn cmd_vm(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", VM_HELP);
        return 0;
    }
    if args.is_empty() {
        errln!("usage: enxio vm <list|install|use|reinstall|remove|current|data> ...");
        return 2;
    }
    let sub = args[0].as_str();
    let rest = &args[1..];
    let home = vm_home(rest);
    let vm = vm::Vm::new(home);
    let pos = positionals(rest, &["--home", "--as", "--from"]);
    match sub {
        "list" => match vm.list() {
            Ok(entries) => {
                outln!("VERSIONS");
                if entries.is_empty() {
                    outln!("  (none installed)");
                }
                for e in &entries {
                    outln!(
                        "  {} {} path={}",
                        if e.active { "*" } else { "-" },
                        e.version,
                        e.path.display()
                    );
                }
                match vm.current() {
                    Ok(Some(a)) => outln!("active: {}", a),
                    Ok(None) => outln!("active: none"),
                    Err(e) => {
                        errln!("error: {}", e);
                        return 1;
                    }
                }
                outln!("data: {}", vm.data_dir().display());
                0
            }
            Err(e) => {
                errln!("error: {}", e);
                1
            }
        },
        "current" => match vm.current() {
            Ok(Some(a)) => {
                outln!("{}", a);
                0
            }
            Ok(None) => {
                outln!("none");
                0
            }
            Err(e) => {
                errln!("error: {}", e);
                1
            }
        },
        "install" => {
            let source = match pos.first() {
                Some(s) => PathBuf::from(s),
                None => {
                    errln!("error: vm install requires <dir>");
                    return 2;
                }
            };
            let as_version = flag_value(rest, "--as");
            let force = rest.iter().any(|a| a == "--force");
            match vm.install(&source, as_version.as_deref(), force) {
                Ok(rep) => {
                    outln!("INSTALLED version={} active={}", rep.version, rep.active);
                    outln!("binaries: {}", rep.copied.join(","));
                    outln!("data: {}", vm.data_dir().display());
                    0
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            }
        }
        "use" => {
            let version = match pos.first() {
                Some(v) => v.clone(),
                None => {
                    errln!("error: vm use requires <version>");
                    return 2;
                }
            };
            match vm.use_version(&version) {
                Ok(_) => {
                    outln!("ACTIVE {}", version);
                    0
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            }
        }
        "reinstall" => {
            let version = match pos.first() {
                Some(v) => v.clone(),
                None => {
                    errln!("error: vm reinstall requires <version>");
                    return 2;
                }
            };
            let from = match flag_value(rest, "--from") {
                Some(f) => PathBuf::from(f),
                None => {
                    errln!("error: vm reinstall requires --from <dir>");
                    return 2;
                }
            };
            match vm.reinstall(&version, &from) {
                Ok(rep) => {
                    outln!(
                        "REINSTALLED version={} active={} data_preserved=true",
                        rep.version, rep.active
                    );
                    outln!("binaries: {}", rep.copied.join(","));
                    0
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            }
        }
        "remove" => {
            let version = match pos.first() {
                Some(v) => v.clone(),
                None => {
                    errln!("error: vm remove requires <version>");
                    return 2;
                }
            };
            match vm.remove(&version) {
                Ok(_) => {
                    outln!("REMOVED {}", version);
                    0
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            }
        }
        "data" => match vm.data_info() {
            Ok((dir, files, bytes)) => {
                outln!("DATA {} files={} bytes={}", dir.display(), files, bytes);
                0
            }
            Err(e) => {
                errln!("error: {}", e);
                1
            }
        },
        "verify" => match pos.first() {
            Some(version) => match vm.verify_version(version) {
                Ok(n) => {
                    outln!("VERIFY OK version={} files={}", version, n);
                    0
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            },
            None => match vm.verify_all() {
                Ok(entries) => {
                    if entries.is_empty() {
                        outln!("VERIFY OK versions=0");
                    } else {
                        for (ver, n) in &entries {
                            outln!("VERIFY OK version={} files={}", ver, n);
                        }
                    }
                    0
                }
                Err(e) => {
                    errln!("error: {}", e);
                    1
                }
            },
        },
        other => {
            errln!("error: unknown vm subcommand {:?}", other);
            2
        }
    }
}

pub const LAUNCHER_USAGE: &str = "\
enxio-launcher — ENXIO-SERVER version manager / launcher

USAGE:
  enxio-launcher [--home <dir>]                 show active version and installed versions
  enxio-launcher list [--home <dir>]
  enxio-launcher install <dir> [--as <version>] [--force] [--home <dir>]
  enxio-launcher use <version> [--home <dir>]
  enxio-launcher reinstall <version> --from <dir> [--home <dir>]
  enxio-launcher remove <version> [--home <dir>]
  enxio-launcher current [--home <dir>]
  enxio-launcher data [--home <dir>]
  enxio-launcher verify [<version>] [--home <dir>]
  enxio-launcher launch <app|cli|daemon> [-- <args>...]
  enxio-launcher --version

Versions live in <home>/versions/<version>/ (default home: ~/.enxio, override with
ENXIO_HOME or --home). User data in <home>/data/ is never modified or removed by
version operations. `launch` runs the active version's binary directly.
";

pub fn run_launcher(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--version" || a == "-V") {
        outln!("enxio-launcher {}", VERSION);
        return 0;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", LAUNCHER_USAGE);
        return 0;
    }
    if args.is_empty() {
        let home = vm::default_home();
        let vm = vm::Vm::new(home);
        print!("{}", LAUNCHER_USAGE);
        match vm.current() {
            Ok(Some(a)) => outln!("active: {}", a),
            Ok(None) => outln!("active: none"),
            Err(e) => outln!("active: error ({})", e),
        }
        if let Ok(entries) = vm.list() {
            for e in entries {
                outln!("  {} {}", if e.active { "*" } else { "-" }, e.version);
            }
        }
        return 0;
    }
    match args[0].as_str() {
        "launch" => {
            let home = vm_home(&args[1..]);
            let vm = vm::Vm::new(home);
            let active = match vm.current() {
                Ok(Some(a)) => a,
                Ok(None) => {
                    errln!("error: no active version; install one with `enxio-launcher install <dir>`");
                    return 1;
                }
                Err(e) => {
                    errln!("error: {}", e);
                    return 1;
                }
            };
            let target = args.get(1).map(|s| s.as_str()).unwrap_or("app");
            let bin = match target {
                "app" | "gui" => "enxio-app",
                "cli" => "enxio",
                "daemon" => "enxio-serverd",
                other => {
                    errln!("error: unknown launch target {:?} (app|cli|daemon)", other);
                    return 2;
                }
            };
            if let Err(e) = vm.verify_version(&active) {
                errln!("error: refusing to launch: {}", e);
                return 1;
            }
            let path = vm.binary_path(&active, bin);
            if !path.is_file() {
                errln!(
                    "error: active version {} does not contain {} ({})",
                    active,
                    bin,
                    path.display()
                );
                return 1;
            }
            let mut extra: Vec<String> = Vec::new();
            let mut i = 2;
            while i < args.len() {
                if args[i] == "--" {
                    i += 1;
                    continue;
                }
                if args[i] == "--home" {
                    i += 2;
                    continue;
                }
                extra.push(args[i].clone());
                i += 1;
            }
            match std::process::Command::new(&path).args(&extra).status() {
                Ok(status) => status.code().unwrap_or(1),
                Err(e) => {
                    errln!("error: failed to launch {}: {}", path.display(), e);
                    1
                }
            }
        }
        "list" | "install" | "use" | "reinstall" | "remove" | "current" | "data" | "verify" => {
            cmd_vm(args)
        }
        other => {
            errln!("error: unknown launcher command {:?}", other);
            eprint!("{}", LAUNCHER_USAGE);
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selfcheck_passes() {
        assert_eq!(cmd_selfcheck(), 0);
    }

    #[test]
    fn version_command() {
        assert_eq!(run_cli(&["--version".to_string()]), 0);
        assert_eq!(run_cli(&["version".to_string()]), 0);
    }

    #[test]
    fn trace_export_and_append_cli() {
        let dir = std::env::temp_dir().join(format!("enxio-trace-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("manual.trace");
        let f = file.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "append".to_string(),
                f.clone(),
                "--kind".to_string(),
                "review".to_string(),
                "--payload".to_string(),
                "pr=1".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "append".to_string(),
                f.clone(),
                "--kind".to_string(),
                "tick".to_string(),
                "--payload".to_string(),
                r#"{"n":2}"#.to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["trace".to_string(), "verify".to_string(), f.clone()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "export".to_string(),
                f.clone(),
                "--json".to_string(),
            ]),
            0
        );
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "append".to_string(),
                f.clone(),
                "--kind".to_string(),
                "x".to_string(),
            ]),
            2
        );
        let tampered = dir.join("bad.trace");
        fs::write(&tampered, text.replacen("pr=1", "pr=9", 1)).unwrap();
        let tf = tampered.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "append".to_string(),
                tf.clone(),
                "--kind".to_string(),
                "x".to_string(),
                "--payload".to_string(),
                "y".to_string(),
            ]),
            1
        );
        assert_eq!(
            run_cli(&["trace".to_string(), "export".to_string(), tf.clone()]),
            1
        );
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "export".to_string(),
                tf.clone(),
                "--json".to_string(),
            ]),
            1
        );
        assert_eq!(
            run_cli(&["trace".to_string(), "bogus".to_string(), f]),
            2
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn router_plan_json_cli() {
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        assert_eq!(
            run_cli(&["router".to_string(), "plan".to_string(), inv.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "plan".to_string(),
                inv.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(run_cli(&["router".to_string(), "plan".to_string()]), 2);
        let dir = std::env::temp_dir().join(format!("enxio-router-plan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.json");
        fs::write(&bad, r#"{"nodes":[{"id":"x"}]}"#).unwrap();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "plan".to_string(),
                bad.to_string_lossy().to_string(),
            ]),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn router_simulate_cli() {
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        assert_eq!(
            run_cli(&["router".to_string(), "simulate".to_string(), inv.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "simulate".to_string(),
                inv.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(run_cli(&["router".to_string(), "simulate".to_string()]), 2);
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "simulate".to_string(),
                "/nonexistent-enxio-inventory.json".to_string(),
            ]),
            1
        );
        let dir = std::env::temp_dir().join(format!("enxio-router-sim-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.json");
        fs::write(&bad, r#"{"nodes":[{"id":"x"}]}"#).unwrap();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "simulate".to_string(),
                bad.to_string_lossy().to_string(),
            ]),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn router_diff_and_rollback_cli() {
        let dir = std::env::temp_dir().join(format!("enxio-diff-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        let ops = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/reconfigure-ops.json");
        let changed = dir.join("changed.json");
        let c = changed.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                inv.to_string(),
                ops.to_string(),
                "--out".to_string(),
                c.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "diff".to_string(),
                inv.to_string(),
                c.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "diff".to_string(),
                inv.to_string(),
                c.clone(),
                "--json".to_string(),
            ]),
            0
        );
        let rb = dir.join("rollback.json");
        let r = rb.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "rollback".to_string(),
                inv.to_string(),
                c.clone(),
                "--out".to_string(),
                r.clone(),
            ]),
            0
        );
        let restored = dir.join("restored.json");
        let rs = restored.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                c.clone(),
                r.clone(),
                "--out".to_string(),
                rs.clone(),
            ]),
            0
        );
        let a = load_inventory(inv).unwrap();
        let b = load_inventory(&rs).unwrap();
        assert_eq!(a.attestation(), b.attestation());
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "rollback".to_string(),
                inv.to_string(),
                c.clone(),
            ]),
            2
        );
        assert_eq!(
            run_cli(&["router".to_string(), "diff".to_string(), inv.to_string()]),
            2
        );
        let dry_out = dir.join("should-not-exist.json");
        let d = dry_out.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                inv.to_string(),
                ops.to_string(),
                "--dry-run".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                inv.to_string(),
                ops.to_string(),
                "--dry-run".to_string(),
                "--out".to_string(),
                d.clone(),
            ]),
            0
        );
        assert!(!Path::new(&d).exists(), "dry-run must not write the output file");
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                inv.to_string(),
                ops.to_string(),
            ]),
            2
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn router_mutation_provenance_cli() {
        let dir = std::env::temp_dir().join(format!("enxio-prov-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        let ops = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/reconfigure-ops.json");
        let out = dir.join("changed.json");
        let trace = dir.join("prov.trace");
        let o = out.to_string_lossy().to_string();
        let t = trace.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                inv.to_string(),
                ops.to_string(),
                "--out".to_string(),
                o.clone(),
                "--trace".to_string(),
                t.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["trace".to_string(), "verify".to_string(), t.clone()]),
            0
        );
        let text = fs::read_to_string(&trace).unwrap();
        assert!(text.contains("\"kind\":\"reconfigure\""));
        assert_eq!(text.lines().count(), 1);
        let rb = dir.join("rollback.json");
        let r = rb.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "rollback".to_string(),
                inv.to_string(),
                o.clone(),
                "--out".to_string(),
                r.clone(),
                "--trace".to_string(),
                t.clone(),
            ]),
            0
        );
        let text2 = fs::read_to_string(&trace).unwrap();
        assert_eq!(text2.lines().count(), 2);
        assert!(text2.contains("\"kind\":\"rollback\""));
        assert_eq!(
            run_cli(&["trace".to_string(), "verify".to_string(), t.clone()]),
            0
        );
        let dry_trace = dir.join("dry.trace");
        let dt = dry_trace.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                inv.to_string(),
                ops.to_string(),
                "--dry-run".to_string(),
                "--trace".to_string(),
                dt.clone(),
            ]),
            0
        );
        assert!(!Path::new(&dt).exists(), "dry-run must not write the trace");
        let bad_trace = dir.join("bad.trace");
        fs::write(&bad_trace, text2.replacen("reconfigure", "tampered", 1)).unwrap();
        let bt = bad_trace.to_string_lossy().to_string();
        let bad_out = dir.join("should-not-exist.json");
        let bo = bad_out.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "reconfigure".to_string(),
                inv.to_string(),
                ops.to_string(),
                "--out".to_string(),
                bo.clone(),
                "--trace".to_string(),
                bt.clone(),
            ]),
            1
        );
        assert!(!Path::new(&bo).exists(), "invalid trace must abort before writing output");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn router_merge_split_trace_cli() {
        let dir = std::env::temp_dir().join(format!("enxio-ms-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let a = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        let b = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory-extra.json");
        let merged = dir.join("merged.json");
        let trace = dir.join("ms.trace");
        let m = merged.to_string_lossy().to_string();
        let t = trace.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "merge".to_string(),
                a.to_string(),
                b.to_string(),
                "--out".to_string(),
                m.clone(),
                "--trace".to_string(),
                t.clone(),
            ]),
            0
        );
        let split_dir = dir.join("split");
        let sd = split_dir.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "split".to_string(),
                m.clone(),
                "--tag".to_string(),
                "pool-b".to_string(),
                "--out-dir".to_string(),
                sd.clone(),
                "--trace".to_string(),
                t.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["trace".to_string(), "verify".to_string(), t.clone()]),
            0
        );
        let text = fs::read_to_string(&trace).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("\"kind\":\"merge\""));
        assert!(text.contains("\"kind\":\"split\""));
        let bad = dir.join("bad.trace");
        fs::write(&bad, text.replacen("merge", "tampered", 1)).unwrap();
        let no_out = dir.join("no.json");
        let no = no_out.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "merge".to_string(),
                a.to_string(),
                b.to_string(),
                "--out".to_string(),
                no.clone(),
                "--trace".to_string(),
                bad.to_string_lossy().to_string(),
            ]),
            1
        );
        assert!(!Path::new(&no).exists(), "invalid trace must abort merge before writing");
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "merge".to_string(),
                a.to_string(),
                b.to_string(),
                "--out".to_string(),
                no.clone(),
                "--trace".to_string(),
            ]),
            2
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn router_attestation_cli() {
        let dir = std::env::temp_dir().join(format!("enxio-attest-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        let rec = dir.join("att.json");
        let r = rec.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "attest".to_string(),
                inv.to_string(),
                "--out".to_string(),
                r.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "check-attestation".to_string(),
                inv.to_string(),
                r.clone(),
            ]),
            0
        );
        let text = fs::read_to_string(&rec).unwrap();
        assert!(text.contains("\"attestation\""));
        assert!(text.contains("\"reality\":\"SIMULATION\""));
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "attest".to_string(),
                inv.to_string(),
                "--nonce".to_string(),
                "has space".to_string(),
            ]),
            2
        );
        let tampered = dir.join("tampered.json");
        fs::write(&tampered, text.replace("\"opt_in_nodes\":2", "\"opt_in_nodes\":1")).unwrap();
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "check-attestation".to_string(),
                inv.to_string(),
                tampered.to_string_lossy().to_string(),
            ]),
            1
        );
        assert_eq!(
            run_cli(&[
                "router".to_string(),
                "check-attestation".to_string(),
                inv.to_string(),
            ]),
            2
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bench_cli_large_fleet() {
        assert_eq!(
            run_cli(&[
                "bench".to_string(),
                "--count".to_string(),
                "150".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "bench".to_string(),
                "--count".to_string(),
                "120".to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["bench".to_string(), "--count".to_string(), "0".to_string()]),
            2
        );
        assert_eq!(
            run_cli(&["bench".to_string(), "--count".to_string(), "abc".to_string()]),
            2
        );
    }

    #[test]
    fn audit_cli() {
        let spec = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-100tb.json");
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        assert_eq!(
            run_cli(&["audit".to_string(), spec.to_string(), inv.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                spec.to_string(),
                inv.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        let dir = std::env::temp_dir().join(format!("enxio-audit-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let trace = dir.join("t.trace");
        let t = trace.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "append".to_string(),
                t.clone(),
                "--kind".to_string(),
                "audit".to_string(),
                "--payload".to_string(),
                "x".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                spec.to_string(),
                inv.to_string(),
                "--trace".to_string(),
                t.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                spec.to_string(),
                inv.to_string(),
                "--trace".to_string(),
                t.clone(),
                "--json".to_string(),
            ]),
            0
        );
        let tampered = dir.join("bad.trace");
        fs::write(&tampered, fs::read_to_string(&trace).unwrap().replacen("audit", "tampered", 1)).unwrap();
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                spec.to_string(),
                inv.to_string(),
                "--trace".to_string(),
                tampered.to_string_lossy().to_string(),
            ]),
            1
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                spec.to_string(),
                inv.to_string(),
                "--trace".to_string(),
            ]),
            2
        );
        assert_eq!(run_cli(&["audit".to_string(), spec.to_string()]), 2);
        assert_eq!(run_cli(&["audit".to_string(), "--help".to_string()]), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_state_dir_cli() {
        let spec = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-100tb.json");
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        let dir = std::env::temp_dir().join(format!("enxio-audit-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let d = dir.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&["audit".to_string(), "--state-dir".to_string(), d.clone()]),
            1,
            "empty state dir must fail"
        );
        fs::write(dir.join("spec.json"), fs::read_to_string(spec).unwrap()).unwrap();
        assert_eq!(
            run_cli(&["audit".to_string(), "--state-dir".to_string(), d.clone()]),
            1,
            "missing inventory.json must fail"
        );
        fs::write(dir.join("inventory.json"), fs::read_to_string(inv).unwrap()).unwrap();
        assert_eq!(
            run_cli(&["audit".to_string(), "--state-dir".to_string(), d.clone()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                "--state-dir".to_string(),
                d.clone(),
                "--json".to_string(),
            ]),
            0
        );
        let trace = dir.join("daemon.trace");
        let t = trace.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "trace".to_string(),
                "append".to_string(),
                t.clone(),
                "--kind".to_string(),
                "tick".to_string(),
                "--payload".to_string(),
                "p1".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["audit".to_string(), "--state-dir".to_string(), d.clone()]),
            0,
            "daemon.trace in state dir is picked up automatically"
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                "--state-dir".to_string(),
                d.clone(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                spec.to_string(),
                "--state-dir".to_string(),
                d.clone(),
            ]),
            2,
            "positional spec + --state-dir must be rejected"
        );
        assert_eq!(
            run_cli(&["audit".to_string(), "--state-dir".to_string()]),
            2
        );
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                "--state-dir".to_string(),
                dir.join("nope").to_string_lossy().to_string(),
            ]),
            1
        );
        let tampered = dir.join("bad.trace");
        fs::write(&tampered, fs::read_to_string(&trace).unwrap().replacen("tick", "tampered", 1)).unwrap();
        assert_eq!(
            run_cli(&[
                "audit".to_string(),
                "--state-dir".to_string(),
                d.clone(),
                "--trace".to_string(),
                tampered.to_string_lossy().to_string(),
            ]),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn subcommand_help_cli() {
        for cmd in ["spec", "capsule", "router", "trace", "daemon", "vm", "bench", "audit", "vault", "doctor"] {
            assert_eq!(
                run_cli(&[cmd.to_string(), "--help".to_string()]),
                0,
                "{} --help",
                cmd
            );
            assert_eq!(
                run_cli(&["help".to_string(), cmd.to_string()]),
                0,
                "help {}",
                cmd
            );
        }
        assert_eq!(run_cli(&["help".to_string(), "bogus".to_string()]), 2);
    }

    #[test]
    fn unknown_command_is_usage_error() {
        assert_eq!(run_cli(&["nope".to_string()]), 2);
    }

    #[test]
    fn spec_diff_cli() {
        let a = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-100tb.json");
        let b = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-small.json");
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "diff".to_string(),
                a.to_string(),
                a.to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "diff".to_string(),
                a.to_string(),
                b.to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["spec".to_string(), "diff".to_string(), a.to_string()]),
            2
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "diff".to_string(),
                a.to_string(),
                b.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "show".to_string(),
                a.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "quota".to_string(),
                a.to_string(),
                "--json".to_string(),
            ]),
            0
        );
    }

    #[test]
    fn spec_quota_cli() {
        let fleet = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fleet-specs.json");
        let single = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-100tb.json");
        assert_eq!(
            run_cli(&["spec".to_string(), "quota".to_string(), fleet.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "quota".to_string(),
                single.to_string(),
                fleet.to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["spec".to_string(), "quota".to_string()]),
            2
        );
    }

    #[test]
    fn spec_validate_fleet_cli() {
        let fleet = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fleet-specs.json");
        let single = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-small.json");
        let spec100 = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-100tb.json");
        assert_eq!(
            run_cli(&["spec".to_string(), "validate".to_string(), fleet.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "validate".to_string(),
                fleet.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["spec".to_string(), "validate".to_string(), single.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "plan".to_string(),
                fleet.to_string(),
            ]),
            1
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "show".to_string(),
                fleet.to_string(),
            ]),
            1
        );
        assert_eq!(
            run_cli(&["spec".to_string(), "validate".to_string(), spec100.to_string()]),
            0
        );
        assert_eq!(run_cli(&["spec".to_string(), "validate".to_string()]), 2);
    }

    #[test]
    fn spec_plan_cli() {
        let spec = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-100tb.json");
        let small = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/spec-small.json");
        assert_eq!(
            run_cli(&["spec".to_string(), "plan".to_string(), spec.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "plan".to_string(),
                spec.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["spec".to_string(), "plan".to_string(), small.to_string()]),
            0
        );
        assert_eq!(run_cli(&["spec".to_string(), "plan".to_string()]), 2);
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "plan".to_string(),
                "/nonexistent-enxio-plan.json".to_string(),
            ]),
            1
        );
        let dir = std::env::temp_dir().join(format!("enxio-plan-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.json");
        fs::write(
            &bad,
            r#"{"name":"bad-spec","capacity":{"disk_gb":10,"ram_gb":1,"vram_gb":0,"nvme_gb":0},"os":"linux","ports":[],"labels":{"Bad Key":"x"}}"#,
        )
        .unwrap();
        assert_eq!(
            run_cli(&[
                "spec".to_string(),
                "plan".to_string(),
                bad.to_string_lossy().to_string(),
            ]),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vault_refs_cli() {
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        let extra = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory-extra.json");
        assert_eq!(
            run_cli(&["vault".to_string(), "refs".to_string(), inv.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "refs".to_string(),
                inv.to_string(),
                extra.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["vault".to_string(), "refs".to_string(), inv.to_string(), "--json".to_string()]),
            0
        );
        assert_eq!(run_cli(&["vault".to_string(), "refs".to_string()]), 2);
        assert_eq!(run_cli(&["vault".to_string(), "bogus".to_string()]), 2);
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "refs".to_string(),
                "/nonexistent-enxio-vault.json".to_string(),
            ]),
            1
        );
        let dir = std::env::temp_dir().join(format!("enxio-vault-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.json");
        fs::write(&bad, r#"{"auth_ref":"vault:Bad Name!","other":"vault:"}"#).unwrap();
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "refs".to_string(),
                bad.to_string_lossy().to_string(),
            ]),
            1
        );
        let good = dir.join("good.json");
        fs::write(&good, r#"{"a":"vault:sg-1","b":["vault:sg-1","vault:eu-1"],"c":"plain"}"#).unwrap();
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "refs".to_string(),
                good.to_string_lossy().to_string(),
            ]),
            0
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vault_init_and_check_cli() {
        let inv = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/router-inventory.json");
        let dir = std::env::temp_dir().join(format!("enxio-vault-check-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let vault = dir.join("vault.json");
        let vs = vault.to_string_lossy().to_string();
        assert_eq!(run_cli(&["vault".to_string(), "init".to_string(), vs.clone()]), 0);
        assert_eq!(run_cli(&["vault".to_string(), "init".to_string(), vs.clone()]), 1);
        assert_eq!(run_cli(&["vault".to_string(), "init".to_string()]), 2);
        fs::write(
            &vault,
            r#"{"secrets":{"eu-1":"s3cr3t-eu","sg-1":"s3cr3t-sg","unused-1":"x"},"version":1}"#,
        )
        .unwrap();
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "check".to_string(),
                vs.clone(),
                inv.to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "check".to_string(),
                vs.clone(),
                inv.to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(run_cli(&["vault".to_string(), "check".to_string(), vs.clone()]), 2);
        assert_eq!(run_cli(&["vault".to_string(), "bogus".to_string()]), 2);
        fs::write(&vault, r#"{"secrets":{"eu-1":"s3cr3t-eu"},"version":1}"#).unwrap();
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "check".to_string(),
                vs.clone(),
                inv.to_string(),
            ]),
            1
        );
        fs::write(&vault, r#"{"secrets":{"eu-1":"","sg-1":"x"},"version":1}"#).unwrap();
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "check".to_string(),
                vs.clone(),
                inv.to_string(),
            ]),
            1
        );
        fs::write(&vault, r#"{"secrets":{"eu-1":"a","sg-1":"b"},"version":2}"#).unwrap();
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "check".to_string(),
                vs.clone(),
                inv.to_string(),
            ]),
            1
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::write(&vault, r#"{"secrets":{"eu-1":"a","sg-1":"b"},"version":1}"#).unwrap();
            fs::set_permissions(&vault, fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(
                run_cli(&[
                    "vault".to_string(),
                    "check".to_string(),
                    vs.clone(),
                    inv.to_string(),
                ]),
                1
            );
            fs::set_permissions(&vault, fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(
                run_cli(&[
                    "vault".to_string(),
                    "check".to_string(),
                    vs.clone(),
                    inv.to_string(),
                ]),
                0
            );
        }
        assert_eq!(
            run_cli(&[
                "vault".to_string(),
                "check".to_string(),
                vs.clone(),
                "/nonexistent-enxio-manifest.json".to_string(),
            ]),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_cli() {
        let dir = std::env::temp_dir().join(format!("enxio-doctor-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ds = dir.to_string_lossy().to_string();
        assert_eq!(run_cli(&["doctor".to_string(), "--state-dir".to_string(), ds.clone()]), 0);
        assert_eq!(
            run_cli(&[
                "doctor".to_string(),
                "--state-dir".to_string(),
                ds.clone(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(run_cli(&["doctor".to_string(), "--state-dir".to_string()]), 2);
        assert_eq!(
            run_cli(&[
                "doctor".to_string(),
                "--state-dir".to_string(),
                dir.join("missing").to_string_lossy().to_string(),
            ]),
            1
        );
        fs::write(
            dir.join("spec.json"),
            include_str!("../../../examples/spec-small.json"),
        )
        .unwrap();
        fs::write(
            dir.join("inventory.json"),
            include_str!("../../../examples/router-inventory.json"),
        )
        .unwrap();
        let mut trace = ProofTrace::new();
        trace.append("tick", "1");
        fs::write(dir.join("daemon.trace"), trace.to_text()).unwrap();
        fs::write(dir.join("heartbeat.json"), r#"{"status":"ok","tick":1}"#).unwrap();
        assert_eq!(run_cli(&["doctor".to_string(), "--state-dir".to_string(), ds.clone()]), 0);
        fs::write(dir.join("spec.json"), r#"{"name":"bad"}"#).unwrap();
        assert_eq!(run_cli(&["doctor".to_string(), "--state-dir".to_string(), ds.clone()]), 1);
        fs::write(
            dir.join("spec.json"),
            include_str!("../../../examples/spec-small.json"),
        )
        .unwrap();
        fs::write(dir.join("daemon.trace"), "tampered\n").unwrap();
        assert_eq!(run_cli(&["doctor".to_string(), "--state-dir".to_string(), ds.clone()]), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vm_cli_flow() {
        let root = std::env::temp_dir().join(format!("enxio-vm-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        fs::create_dir_all(home.join("data")).unwrap();
        fs::write(home.join("data/user.json"), r#"{"keep":true}"#).unwrap();
        let src = root.join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("VERSION"), "0.9.0\n").unwrap();
        fs::write(src.join("enxio"), "fake-binary").unwrap();
        let hs = home.to_string_lossy().to_string();
        let ss = src.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "vm".to_string(),
                "install".to_string(),
                ss.clone(),
                "--home".to_string(),
                hs.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&["vm".to_string(), "current".to_string(), "--home".to_string(), hs.clone()]),
            0
        );
        assert_eq!(
            run_cli(&["vm".to_string(), "list".to_string(), "--home".to_string(), hs.clone()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "vm".to_string(),
                "reinstall".to_string(),
                "0.9.0".to_string(),
                "--from".to_string(),
                ss.clone(),
                "--home".to_string(),
                hs.clone(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "vm".to_string(),
                "remove".to_string(),
                "0.9.0".to_string(),
                "--home".to_string(),
                hs.clone(),
            ]),
            1
        );
        assert_eq!(
            run_cli(&[
                "vm".to_string(),
                "verify".to_string(),
                "--home".to_string(),
                hs.clone(),
            ]),
            0
        );
        assert_eq!(
            fs::read_to_string(home.join("data/user.json")).unwrap(),
            r#"{"keep":true}"#
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn launcher_version_and_usage() {
        assert_eq!(run_launcher(&["--version".to_string()]), 0);
        assert_eq!(run_launcher(&["--help".to_string()]), 0);
        assert_eq!(run_launcher(&["bogus".to_string()]), 2);
    }

    #[test]
    fn capsule_plan_json_cli() {
        let cap = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/capsule.json");
        assert_eq!(
            run_cli(&["capsule".to_string(), "plan".to_string(), cap.to_string()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "capsule".to_string(),
                "plan".to_string(),
                cap.to_string(),
                "--check".to_string(),
                "api.example.com".to_string(),
                "--check".to_string(),
                "evil.example.com".to_string(),
                "--check-port".to_string(),
                "443".to_string(),
                "--check-port".to_string(),
                "80".to_string(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(
            run_cli(&[
                "capsule".to_string(),
                "plan".to_string(),
                cap.to_string(),
                "--check-port".to_string(),
                "0".to_string(),
            ]),
            2
        );
        assert_eq!(
            run_cli(&[
                "capsule".to_string(),
                "plan".to_string(),
                "/nonexistent-capsule.json".to_string(),
            ]),
            1
        );
    }

    #[test]
    fn capsule_verify_cli() {
        let cap = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/capsule.json");
        let root = std::env::temp_dir().join(format!("enxio-capsule-verify-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let rs = root.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "capsule".to_string(),
                "materialize".to_string(),
                cap.to_string(),
                "--root".to_string(),
                rs.clone(),
            ]),
            0
        );
        let value = read_json(cap).unwrap();
        let spec = CapsuleSpec::from_json(&value).unwrap();
        let cap_dir = root.join("capsules").join(spec.fingerprint());
        let cd = cap_dir.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&["capsule".to_string(), "verify".to_string(), cd.clone()]),
            0
        );
        assert_eq!(
            run_cli(&[
                "capsule".to_string(),
                "verify".to_string(),
                cd.clone(),
                "--json".to_string(),
            ]),
            0
        );
        assert_eq!(run_cli(&["capsule".to_string(), "verify".to_string()]), 2);
        assert_eq!(
            run_cli(&[
                "capsule".to_string(),
                "verify".to_string(),
                root.join("nope").to_string_lossy().to_string(),
            ]),
            1
        );
        let audit = cap_dir.join("audit.trace");
        let good = fs::read_to_string(&audit).unwrap();
        fs::write(&audit, good.replacen("materialize", "tampered", 1)).unwrap();
        assert_eq!(
            run_cli(&["capsule".to_string(), "verify".to_string(), cd.clone()]),
            1
        );
        fs::write(&audit, &good).unwrap();
        let policy_path = cap_dir.join("policy.json");
        let policy = fs::read_to_string(&policy_path).unwrap();
        fs::write(&policy_path, policy.replacen("\"network_default\":\"deny\"", "\"network_default\":\"allow\"", 1)).unwrap();
        assert_eq!(
            run_cli(&["capsule".to_string(), "verify".to_string(), cd.clone()]),
            1
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn capsule_run_cli() {
        let cap = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/capsule.json");
        let root = std::env::temp_dir().join(format!("enxio-capsule-run-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let rs = root.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&[
                "capsule".to_string(),
                "materialize".to_string(),
                cap.to_string(),
                "--root".to_string(),
                rs.clone(),
            ]),
            0
        );
        let value = read_json(cap).unwrap();
        let spec = CapsuleSpec::from_json(&value).unwrap();
        let cap_dir = root.join("capsules").join(spec.fingerprint());
        let cd = cap_dir.to_string_lossy().to_string();
        std::env::set_var("ENXIO_TEST_SECRET_LEAK", "must-not-pass");
        let mut args = vec!["capsule".to_string(), "run".to_string(), cd.clone(), "--".to_string()];
        #[cfg(unix)]
        args.extend(["sh", "-c", "echo hi > marker.txt; env > env.txt"].iter().map(|x| x.to_string()));
        #[cfg(windows)]
        args.extend(["cmd", "/C", "echo hi> marker.txt & set > env.txt"].iter().map(|x| x.to_string()));
        let rc = run_cli(&args);
        std::env::remove_var("ENXIO_TEST_SECRET_LEAK");
        assert_eq!(rc, 0);
        let work = cap_dir.join("work");
        assert!(work.join("marker.txt").exists());
        let env_text = fs::read_to_string(work.join("env.txt")).unwrap();
        assert!(env_text.contains("ENXIO_CAPSULE=router-sandbox"));
        assert!(!env_text.contains("ENXIO_TEST_SECRET_LEAK"));
        assert!(!env_text.contains("must-not-pass"));
        let trace = enxio_core::trace::ProofTrace::from_text(&fs::read_to_string(cap_dir.join("audit.trace")).unwrap()).unwrap();
        assert_eq!(trace.records.len(), 3);
        assert_eq!(trace.records[1].kind, "exec-start");
        assert_eq!(trace.records[2].kind, "exec-exit");
        assert_eq!(run_cli(&["capsule".to_string(), "verify".to_string(), cd.clone()]), 0);
        #[cfg(unix)]
        let exit_args = vec!["capsule".to_string(), "run".to_string(), cd.clone(), "--".to_string(), "sh".to_string(), "-c".to_string(), "exit 3".to_string()];
        #[cfg(windows)]
        let exit_args = vec!["capsule".to_string(), "run".to_string(), cd.clone(), "--".to_string(), "cmd".to_string(), "/C".to_string(), "exit 3".to_string()];
        assert_eq!(run_cli(&exit_args), 3);
        assert_eq!(run_cli(&["capsule".to_string(), "run".to_string(), cd.clone()]), 2);
        assert_eq!(run_cli(&["capsule".to_string(), "run".to_string(), cd.clone(), "--".to_string()]), 2);
        assert_eq!(run_cli(&["capsule".to_string(), "run".to_string(), "--".to_string(), "sh".to_string(), "-c".to_string(), "true".to_string()]), 2);
        assert_eq!(
            run_cli(&["capsule".to_string(), "run".to_string(), root.join("nope").to_string_lossy().to_string(), "--".to_string(), "sh".to_string(), "-c".to_string(), "true".to_string()]),
            1
        );
        let audit = cap_dir.join("audit.trace");
        let good = fs::read_to_string(&audit).unwrap();
        fs::write(&audit, good.replacen("materialize", "tampered", 1)).unwrap();
        assert_eq!(
            run_cli(&["capsule".to_string(), "run".to_string(), cd.clone(), "--".to_string(), "sh".to_string(), "-c".to_string(), "true".to_string()]),
            1
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn capsule_capabilities_cli() {
        assert_eq!(run_cli(&["capsule".to_string(), "capabilities".to_string()]), 0);
        assert_eq!(
            run_cli(&["capsule".to_string(), "capabilities".to_string(), "--json".to_string()]),
            0
        );
    }

    #[test]
    fn capsule_run_net_none_cli() {
        let cap = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/capsule.json");
        let root = std::env::temp_dir().join(format!("enxio-capsule-netnone-cli-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let rs = root.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&["capsule".to_string(), "materialize".to_string(), cap.to_string(), "--root".to_string(), rs]),
            0
        );
        let value = read_json(cap).unwrap();
        let spec = CapsuleSpec::from_json(&value).unwrap();
        let cap_dir = root.join("capsules").join(spec.fingerprint());
        let cd = cap_dir.to_string_lossy().to_string();
        assert_eq!(
            run_cli(&["capsule".to_string(), "run".to_string(), cd.clone(), "--bogus".to_string(), "--".to_string(), "sh".to_string(), "-c".to_string(), "true".to_string()]),
            2
        );
        let mut args = vec!["capsule".to_string(), "run".to_string(), cd.clone(), "--net-none".to_string(), "--".to_string()];
        #[cfg(target_os = "linux")]
        {
            args.extend(["sh", "-c", "echo net > net-marker.txt"].iter().map(|x| x.to_string()));
            let probe = std::process::Command::new("unshare").args(["-rn", "--", "true"]).status();
            let avail = matches!(probe, Ok(s) if s.success());
            let rc = run_cli(&args);
            if avail {
                assert_eq!(rc, 0);
                assert!(cap_dir.join("work").join("net-marker.txt").exists());
                let trace = enxio_core::trace::ProofTrace::from_text(&fs::read_to_string(cap_dir.join("audit.trace")).unwrap()).unwrap();
                assert_eq!(trace.records.len(), 3);
                assert!(trace.records[1].payload.contains("isolation=net=none"));
            } else {
                assert_eq!(rc, 1);
                let trace = enxio_core::trace::ProofTrace::from_text(&fs::read_to_string(cap_dir.join("audit.trace")).unwrap()).unwrap();
                assert_eq!(trace.records.len(), 1);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            args.extend(["sh", "-c", "true"].iter().map(|x| x.to_string()));
            assert_eq!(run_cli(&args), 1);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn capsule_check_port_cli() {
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/capsule.json");
        let ok = run_cli(&[
            "capsule".to_string(),
            "plan".to_string(),
            base.to_string(),
            "--check-port".to_string(),
            "443".to_string(),
        ]);
        assert_eq!(ok, 0);
        let bad = run_cli(&[
            "capsule".to_string(),
            "plan".to_string(),
            base.to_string(),
            "--check-port".to_string(),
            "notaport".to_string(),
        ]);
        assert_eq!(bad, 2);
        let zero = run_cli(&[
            "capsule".to_string(),
            "plan".to_string(),
            base.to_string(),
            "--check-port".to_string(),
            "0".to_string(),
        ]);
        assert_eq!(zero, 2);
    }

    #[test]
    fn serverd_ticks_deterministic() {
        let dir = std::env::temp_dir().join(format!("enxio-daemon-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let args = vec![
            "--state-dir".to_string(),
            dir.to_string_lossy().to_string(),
            "--ticks".to_string(),
            "2".to_string(),
            "--interval-ms".to_string(),
            "0".to_string(),
        ];
        assert_eq!(run_serverd(&args), 0);
        let hb = fs::read_to_string(dir.join("heartbeat.json")).unwrap();
        let v = json::parse(&hb).unwrap();
        assert_eq!(v.get("tick").and_then(|x| x.as_u64()), Some(2));
        assert_eq!(v.get("status").and_then(|x| x.as_str()), Some("ok"));
        assert_eq!(v.get("inventory_hash").and_then(|x| x.as_str()), Some("absent"));
        let trace_text = fs::read_to_string(dir.join("daemon.trace")).unwrap();
        let trace = ProofTrace::from_text(&trace_text).unwrap();
        assert!(trace.verify().is_ok());
        assert_eq!(trace.records.len(), 2);
        assert_eq!(trace.head(), v.get("trace_head").unwrap().as_str().unwrap());
        let _ = fs::remove_dir_all(&dir);
    }
}
