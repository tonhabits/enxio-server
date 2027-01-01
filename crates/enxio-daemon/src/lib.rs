//! ENXIO-DAEMON: CLI (`enxio`), daemon (`enxio-serverd`), version manager (`enxio-launcher`).

pub mod vm;

use enxio_capsule::{append_audit, materialize, CapsuleSpec};
use enxio_core::json::{self, Value};
use enxio_core::sha256::sha256_hex;
use enxio_core::spec::{
    diff_specs, fleet_quota, parse_specs, Capacity, OsProfile, PortSpec, VpsSpec, TARGET_GB,
};
use enxio_core::trace::ProofTrace;
use enxio_core::VERSION;
use enxio_router::{Inventory, RouterOp};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

pub const USAGE: &str = "\
enxio — ENXIO-SERVER deterministic CLI (CSTLR-CPM)

USAGE:
  enxio --version | version
  enxio selfcheck
  enxio spec validate <file>
  enxio spec show <file>
  enxio spec diff <from> <to>
  enxio spec quota <file> [<file> ...]
  enxio capsule plan <file> [--check <host>] [--check-port <port>]
  enxio capsule materialize <file> --root <dir>
  enxio router verify <manifest>
  enxio router plan <manifest>
  enxio router merge <a> <b> --out <file>
  enxio router split <manifest> --tag <tag> --out-dir <dir>
  enxio router reconfigure <manifest> <ops.json> --out <file>
  enxio trace verify <file>
  enxio daemon status --state-dir <dir>
  enxio vm list [--home <dir>]
  enxio vm install <dir> [--as <version>] [--force] [--home <dir>]
  enxio vm use <version> [--home <dir>]
  enxio vm reinstall <version> --from <dir> [--home <dir>]
  enxio vm remove <version> [--home <dir>]
  enxio vm current [--home <dir>]
  enxio vm data [--home <dir>]

Hard boundaries: opt-in nodes only, no scanning, no secrets in manifests,
vault: references only. Specs are SIMULATION virtual quotas unless a physical
connector reports measured capacity.
";

fn read_json(path: &str) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {}", path, e))?;
    json::parse(&text).map_err(|e| format!("parse {}: {}", path, e))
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
            println!("enxio {}", VERSION);
            0
        }
        "--help" | "-h" | "help" => {
            print!("{}", USAGE);
            0
        }
        "selfcheck" => cmd_selfcheck(),
        "spec" => cmd_spec(&argv[1..]),
        "capsule" => cmd_capsule(&argv[1..]),
        "router" => cmd_router(&argv[1..]),
        "trace" => cmd_trace(&argv[1..]),
        "daemon" => cmd_daemon(&argv[1..]),
        "vm" => cmd_vm(&argv[1..]),
        other => {
            eprintln!("error: unknown command {:?}", other);
            eprint!("{}", USAGE);
            2
        }
    }
}

fn cmd_selfcheck() -> i32 {
    let digest = sha256_hex(b"abc");
    if digest != "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" {
        eprintln!("SELFCHECK FAIL: sha256 vector mismatch");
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
        eprintln!("SELFCHECK FAIL: spec errors: {}", errors.join("; "));
        return 1;
    }
    let mut trace = ProofTrace::new();
    trace.append("selfcheck", &spec.spec_hash());
    if let Err(e) = trace.verify() {
        eprintln!("SELFCHECK FAIL: trace: {}", e);
        return 1;
    }
    let roundtrip = match ProofTrace::from_text(&trace.to_text()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("SELFCHECK FAIL: trace parse: {}", e);
            return 1;
        }
    };
    if roundtrip != trace {
        eprintln!("SELFCHECK FAIL: trace roundtrip mismatch");
        return 1;
    }
    println!("SELFCHECK OK");
    println!("version: {}", VERSION);
    println!("spec_hash: {}", spec.spec_hash());
    println!("trace_head: {}", trace.head());
    0
}

fn cmd_spec(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: enxio spec <validate|show|diff|quota> <file>");
        return 2;
    }
    let sub = args[0].as_str();
    let pos = positionals(&args[1..], &[]);
    if sub == "quota" {
        if pos.is_empty() {
            eprintln!("error: spec quota requires at least one spec or fleet file");
            return 2;
        }
        let mut specs: Vec<VpsSpec> = Vec::new();
        for path in &pos {
            let value = match read_json(path) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("error: {}", e);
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
                            eprintln!("ERROR: {}", e);
                        }
                        return 1;
                    }
                    specs.append(&mut parsed);
                }
                Err(e) => {
                    eprintln!("error: {}: {}", path, e);
                    return 1;
                }
            }
        }
        print!("{}", fleet_quota(&specs).render());
        return 0;
    }
    if sub == "diff" {
        if pos.len() < 2 {
            eprintln!("error: spec diff requires <from> <to>");
            return 2;
        }
        let load = |path: &str| -> Result<VpsSpec, String> {
            let value = read_json(path)?;
            VpsSpec::from_json(&value)
        };
        let a = match load(&pos[0]) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {}", e);
                return 1;
            }
        };
        let b = match load(&pos[1]) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {}", e);
                return 1;
            }
        };
        let mut errors = a.validate();
        errors.extend(b.validate());
        if !errors.is_empty() {
            for e in &errors {
                eprintln!("ERROR: {}", e);
            }
            return 1;
        }
        print!("{}", diff_specs(&a, &b).render());
        return 0;
    }
    let file = match pos.first() {
        Some(f) => f.clone(),
        None => {
            eprintln!("error: missing spec file");
            return 2;
        }
    };
    let value = match read_json(&file) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 1;
        }
    };
    let spec = match VpsSpec::from_json(&value) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {}", e);
            return 1;
        }
    };
    match sub {
        "validate" => {
            let errors = spec.validate();
            if !errors.is_empty() {
                for e in &errors {
                    eprintln!("ERROR: {}", e);
                }
                return 1;
            }
            println!("SPEC OK");
            println!("name: {}", spec.name);
            println!("claim: {} (virtual quota; no physical capacity claimed)", spec.claim_class());
            println!("spec_hash: {}", spec.spec_hash());
            0
        }
        "show" => {
            let errors = spec.validate();
            if !errors.is_empty() {
                for e in &errors {
                    eprintln!("ERROR: {}", e);
                }
                return 1;
            }
            print!("{}", spec.render());
            0
        }
        other => {
            eprintln!("error: unknown spec subcommand {:?}", other);
            2
        }
    }
}

fn cmd_capsule(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: enxio capsule <plan|materialize> <file> [--check host] [--root dir]");
        return 2;
    }
    let sub = args[0].as_str();
    let pos = positionals(&args[1..], &["--check", "--check-port", "--root"]);
    let file = match pos.first() {
        Some(f) => f.clone(),
        None => {
            eprintln!("error: missing capsule file");
            return 2;
        }
    };
    let value = match read_json(&file) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {}", e);
            return 1;
        }
    };
    let spec = match CapsuleSpec::from_json(&value) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {}", e);
            return 1;
        }
    };
    let errors = spec.validate();
    if !errors.is_empty() {
        for e in &errors {
            eprintln!("ERROR: {}", e);
        }
        return 1;
    }
    match sub {
        "plan" => {
            println!("CAPSULE OK");
            println!("id: {}", spec.id);
            println!("fingerprint: {}", spec.fingerprint());
            println!("network_policy: default-deny, allowlist={}", spec.allowlist.join(","));
            println!("egress_ports: {:?}", spec.egress_ports);
            println!("limits: memory_mb={} disk_mb={} cpu_permille={}", spec.max_memory_mb, spec.max_disk_mb, spec.cpu_quota_permille);
            println!("isolation: {}", enxio_capsule::ISOLATION_CLASS);
            if let Some(host) = flag_value(&args[1..], "--check") {
                let allowed = spec.network_allowed(&host);
                println!("check {}: {}", host, if allowed { "ALLOW" } else { "DENY" });
            }
            if let Some(port_raw) = flag_value(&args[1..], "--check-port") {
                let port: u16 = match port_raw.parse() {
                    Ok(p) if p > 0 => p,
                    _ => {
                        eprintln!("error: invalid --check-port value {:?}", port_raw);
                        return 2;
                    }
                };
                let allowed = spec.port_allowed(port);
                println!("check-port {}: {}", port, if allowed { "ALLOW" } else { "DENY" });
            }
            0
        }
        "materialize" => {
            let root = match flag_value(&args[1..], "--root") {
                Some(r) => PathBuf::from(r),
                None => {
                    eprintln!("error: materialize requires --root <dir>");
                    return 2;
                }
            };
            match materialize(&spec, &root) {
                Ok(inst) => {
                    println!("CAPSULE MATERIALIZED");
                    println!("fingerprint: {}", inst.fingerprint);
                    println!("root: {}", inst.root.display());
                    println!("policy: {}", inst.policy_path.display());
                    println!("audit: {}", inst.audit_path.display());
                    println!("audit_hash: {}", inst.audit_hash);
                    0
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    1
                }
            }
        }
        other => {
            eprintln!("error: unknown capsule subcommand {:?}", other);
            2
        }
    }
}

fn load_inventory(file: &str) -> Result<Inventory, String> {
    let value = read_json(file)?;
    Inventory::from_json(&value)
}

fn cmd_router(args: &[String]) -> i32 {
    if args.is_empty() {
        eprintln!("usage: enxio router <verify|plan|merge|split|reconfigure> ...");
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
                    eprintln!("error: missing inventory manifest");
                    return 2;
                }
            };
            let inv = match load_inventory(&file) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    eprintln!("ERROR: {}", e);
                }
                return 1;
            }
            if sub == "verify" {
                println!("ROUTER OK");
                println!("nodes: {}", inv.nodes.len());
                println!("attestation: {}", inv.attestation());
                println!("network_probe: none (no connections performed)");
                return 0;
            }
            println!("ROUTER PLAN");
            println!("attestation: {}", inv.attestation());
            println!("network_probe: none (plan is descriptive, executed=false)");
            for step in inv.connection_plan() {
                println!(
                    "connect: node={} {}://{}@{}:{} auth_ref={} executed={}",
                    step.node_id, step.protocol, step.user, step.host, step.port, step.auth_ref, step.executed
                );
            }
            for h in inv.health_report() {
                println!(
                    "health: node={} status={} score={} reality={}",
                    h.node_id, h.status, h.health_score, h.reality
                );
            }
            0
        }
        "merge" => {
            let pos = positionals(rest, &["--out"]);
            if pos.len() < 2 {
                eprintln!("error: merge requires two inventory files");
                return 2;
            }
            let out = match flag_value(rest, "--out") {
                Some(o) => o,
                None => {
                    eprintln!("error: merge requires --out <file>");
                    return 2;
                }
            };
            let a = match load_inventory(&pos[0]) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            let b = match load_inventory(&pos[1]) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            match Inventory::merge(&a, &b) {
                Ok(merged) => match fs::write(&out, format!("{}\n", merged.canonical_json())) {
                    Ok(_) => {
                        println!("ROUTER MERGED");
                        println!("nodes: {}", merged.nodes.len());
                        println!("attestation: {}", merged.attestation());
                        println!("out: {}", out);
                        0
                    }
                    Err(e) => {
                        eprintln!("error: write {}: {}", out, e);
                        1
                    }
                },
                Err(e) => {
                    eprintln!("error: {}", e);
                    1
                }
            }
        }
        "split" => {
            let pos = positionals(rest, &["--tag", "--out-dir"]);
            let file = match pos.first() {
                Some(f) => f.clone(),
                None => {
                    eprintln!("error: split requires inventory file");
                    return 2;
                }
            };
            let tag = match flag_value(rest, "--tag") {
                Some(t) => t,
                None => {
                    eprintln!("error: split requires --tag <tag>");
                    return 2;
                }
            };
            let out_dir = match flag_value(rest, "--out-dir") {
                Some(d) => PathBuf::from(d),
                None => {
                    eprintln!("error: split requires --out-dir <dir>");
                    return 2;
                }
            };
            let inv = match load_inventory(&file) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    eprintln!("ERROR: {}", e);
                }
                return 1;
            }
            if let Err(e) = fs::create_dir_all(&out_dir) {
                eprintln!("error: create {}: {}", out_dir.display(), e);
                return 1;
            }
            let (selected, rest_inv) = inv.split_by_tag(&tag);
            let sel_path = out_dir.join("selected.json");
            let rest_path = out_dir.join("rest.json");
            if let Err(e) = fs::write(&sel_path, format!("{}\n", selected.canonical_json())) {
                eprintln!("error: write: {}", e);
                return 1;
            }
            if let Err(e) = fs::write(&rest_path, format!("{}\n", rest_inv.canonical_json())) {
                eprintln!("error: write: {}", e);
                return 1;
            }
            println!("ROUTER SPLIT tag={}", tag);
            println!("selected: {} nodes attestation={} file={}", selected.nodes.len(), selected.attestation(), sel_path.display());
            println!("rest: {} nodes attestation={} file={}", rest_inv.nodes.len(), rest_inv.attestation(), rest_path.display());
            0
        }
        "reconfigure" => {
            let pos = positionals(rest, &["--out"]);
            if pos.len() < 2 {
                eprintln!("error: reconfigure requires <manifest> <ops.json>");
                return 2;
            }
            let out = match flag_value(rest, "--out") {
                Some(o) => o,
                None => {
                    eprintln!("error: reconfigure requires --out <file>");
                    return 2;
                }
            };
            let inv = match load_inventory(&pos[0]) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            let errors = inv.validate();
            if !errors.is_empty() {
                for e in &errors {
                    eprintln!("ERROR: {}", e);
                }
                return 1;
            }
            let ops_value = match read_json(&pos[1]) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            let ops = match RouterOp::parse_ops(&ops_value) {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            match inv.reconfigure(&ops) {
                Ok(changed) => match fs::write(&out, format!("{}\n", changed.canonical_json())) {
                    Ok(_) => {
                        println!("ROUTER RECONFIGURED");
                        println!("ops: {}", ops.len());
                        println!("nodes: {}", changed.nodes.len());
                        println!("attestation: {}", changed.attestation());
                        println!("out: {}", out);
                        0
                    }
                    Err(e) => {
                        eprintln!("error: write {}: {}", out, e);
                        1
                    }
                },
                Err(e) => {
                    eprintln!("error: {}", e);
                    1
                }
            }
        }
        other => {
            eprintln!("error: unknown router subcommand {:?}", other);
            2
        }
    }
}

fn cmd_trace(args: &[String]) -> i32 {
    if args.is_empty() || args[0] != "verify" {
        eprintln!("usage: enxio trace verify <file>");
        return 2;
    }
    let pos = positionals(&args[1..], &[]);
    let file = match pos.first() {
        Some(f) => f.clone(),
        None => {
            eprintln!("error: missing trace file");
            return 2;
        }
    };
    let text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: read {}: {}", file, e);
            return 1;
        }
    };
    let trace = match ProofTrace::from_text(&text) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {}", e);
            return 1;
        }
    };
    match trace.verify() {
        Ok(_) => {
            println!("TRACE OK");
            println!("records: {}", trace.records.len());
            println!("head: {}", trace.head());
            0
        }
        Err(e) => {
            eprintln!("TRACE INVALID: {}", e);
            1
        }
    }
}

fn cmd_daemon(args: &[String]) -> i32 {
    if args.is_empty() || args[0] != "status" {
        eprintln!("usage: enxio daemon status --state-dir <dir>");
        return 2;
    }
    let dir = flag_value(&args[1..], "--state-dir").unwrap_or_else(|| ".enxio".to_string());
    let hb_path = Path::new(&dir).join("heartbeat.json");
    if !hb_path.exists() {
        println!("DAEMON STATUS: no heartbeat at {}", hb_path.display());
        return 0;
    }
    match fs::read_to_string(&hb_path).map_err(|e| e.to_string()).and_then(|t| json::parse(&t)) {
        Ok(v) => {
            println!("DAEMON STATUS");
            println!("heartbeat: {}", json::stringify(&v));
            let trace_path = Path::new(&dir).join("daemon.trace");
            if trace_path.exists() {
                let text = fs::read_to_string(&trace_path).unwrap_or_default();
                match ProofTrace::from_text(&text) {
                    Ok(t) => match t.verify() {
                        Ok(_) => println!("trace: OK records={} head={}", t.records.len(), t.head()),
                        Err(e) => println!("trace: INVALID ({})", e),
                    },
                    Err(e) => println!("trace: PARSE ERROR ({})", e),
                }
            }
            0
        }
        Err(e) => {
            eprintln!("error: {}", e);
            1
        }
    }
}

pub fn run_serverd(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("usage: enxio-serverd [--state-dir <dir>] [--ticks <n>] [--interval-ms <n>]");
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("enxio-serverd {}", VERSION);
        return 0;
    }
    let state_dir = PathBuf::from(
        flag_value(args, "--state-dir").unwrap_or_else(|| ".enxio".to_string()),
    );
    let ticks: u64 = match flag_value(args, "--ticks") {
        Some(v) => match v.parse() {
            Ok(n) => n,
            Err(_) => {
                eprintln!("error: invalid --ticks value {:?}", v);
                return 2;
            }
        },
        None => 0,
    };
    let interval_ms: u64 = match flag_value(args, "--interval-ms") {
        Some(v) => match v.parse() {
            Ok(n) => n,
            Err(_) => {
                eprintln!("error: invalid --interval-ms value {:?}", v);
                return 2;
            }
        },
        None => 1000,
    };
    if let Err(e) = fs::create_dir_all(&state_dir) {
        eprintln!("error: create state dir {}: {}", state_dir.display(), e);
        return 1;
    }
    let inventory_path = state_dir.join("inventory.json");
    let spec_path = state_dir.join("spec.json");
    let trace_path = state_dir.join("daemon.trace");
    let hb_path = state_dir.join("heartbeat.json");
    println!("enxio-serverd {} state={}", VERSION, state_dir.display());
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
                eprintln!("error: audit: {}", e);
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
            eprintln!("error: write heartbeat: {}", e);
            return 1;
        }
        println!(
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
    if args.is_empty() {
        eprintln!("usage: enxio vm <list|install|use|reinstall|remove|current|data> ...");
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
                println!("VERSIONS");
                if entries.is_empty() {
                    println!("  (none installed)");
                }
                for e in &entries {
                    println!(
                        "  {} {} path={}",
                        if e.active { "*" } else { "-" },
                        e.version,
                        e.path.display()
                    );
                }
                match vm.current() {
                    Ok(Some(a)) => println!("active: {}", a),
                    Ok(None) => println!("active: none"),
                    Err(e) => {
                        eprintln!("error: {}", e);
                        return 1;
                    }
                }
                println!("data: {}", vm.data_dir().display());
                0
            }
            Err(e) => {
                eprintln!("error: {}", e);
                1
            }
        },
        "current" => match vm.current() {
            Ok(Some(a)) => {
                println!("{}", a);
                0
            }
            Ok(None) => {
                println!("none");
                0
            }
            Err(e) => {
                eprintln!("error: {}", e);
                1
            }
        },
        "install" => {
            let source = match pos.first() {
                Some(s) => PathBuf::from(s),
                None => {
                    eprintln!("error: vm install requires <dir>");
                    return 2;
                }
            };
            let as_version = flag_value(rest, "--as");
            let force = rest.iter().any(|a| a == "--force");
            match vm.install(&source, as_version.as_deref(), force) {
                Ok(rep) => {
                    println!("INSTALLED version={} active={}", rep.version, rep.active);
                    println!("binaries: {}", rep.copied.join(","));
                    println!("data: {}", vm.data_dir().display());
                    0
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    1
                }
            }
        }
        "use" => {
            let version = match pos.first() {
                Some(v) => v.clone(),
                None => {
                    eprintln!("error: vm use requires <version>");
                    return 2;
                }
            };
            match vm.use_version(&version) {
                Ok(_) => {
                    println!("ACTIVE {}", version);
                    0
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    1
                }
            }
        }
        "reinstall" => {
            let version = match pos.first() {
                Some(v) => v.clone(),
                None => {
                    eprintln!("error: vm reinstall requires <version>");
                    return 2;
                }
            };
            let from = match flag_value(rest, "--from") {
                Some(f) => PathBuf::from(f),
                None => {
                    eprintln!("error: vm reinstall requires --from <dir>");
                    return 2;
                }
            };
            match vm.reinstall(&version, &from) {
                Ok(rep) => {
                    println!(
                        "REINSTALLED version={} active={} data_preserved=true",
                        rep.version, rep.active
                    );
                    println!("binaries: {}", rep.copied.join(","));
                    0
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    1
                }
            }
        }
        "remove" => {
            let version = match pos.first() {
                Some(v) => v.clone(),
                None => {
                    eprintln!("error: vm remove requires <version>");
                    return 2;
                }
            };
            match vm.remove(&version) {
                Ok(_) => {
                    println!("REMOVED {}", version);
                    0
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    1
                }
            }
        }
        "data" => match vm.data_info() {
            Ok((dir, files, bytes)) => {
                println!("DATA {} files={} bytes={}", dir.display(), files, bytes);
                0
            }
            Err(e) => {
                eprintln!("error: {}", e);
                1
            }
        },
        other => {
            eprintln!("error: unknown vm subcommand {:?}", other);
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
  enxio-launcher launch <app|cli|daemon> [-- <args>...]
  enxio-launcher --version

Versions live in <home>/versions/<version>/ (default home: ~/.enxio, override with
ENXIO_HOME or --home). User data in <home>/data/ is never modified or removed by
version operations. `launch` runs the active version's binary directly.
";

pub fn run_launcher(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("enxio-launcher {}", VERSION);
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
            Ok(Some(a)) => println!("active: {}", a),
            Ok(None) => println!("active: none"),
            Err(e) => println!("active: error ({})", e),
        }
        if let Ok(entries) = vm.list() {
            for e in entries {
                println!("  {} {}", if e.active { "*" } else { "-" }, e.version);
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
                    eprintln!("error: no active version; install one with `enxio-launcher install <dir>`");
                    return 1;
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    return 1;
                }
            };
            let target = args.get(1).map(|s| s.as_str()).unwrap_or("app");
            let bin = match target {
                "app" | "gui" => "enxio-app",
                "cli" => "enxio",
                "daemon" => "enxio-serverd",
                other => {
                    eprintln!("error: unknown launch target {:?} (app|cli|daemon)", other);
                    return 2;
                }
            };
            let path = vm.binary_path(&active, bin);
            if !path.is_file() {
                eprintln!(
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
                    eprintln!("error: failed to launch {}: {}", path.display(), e);
                    1
                }
            }
        }
        "list" | "install" | "use" | "reinstall" | "remove" | "current" | "data" => {
            cmd_vm(args)
        }
        other => {
            eprintln!("error: unknown launcher command {:?}", other);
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
