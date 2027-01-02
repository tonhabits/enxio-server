//! ENXIO-CAPSULE: isolated virtual environment policy, materialization, audit.
//!
//! v0.1.0 provides directory-scoped isolation, a default-deny network
//! allowlist, resource policy fields, and a hash-chained audit log. Kernel
//! namespace/cgroup enforcement is a documented next step, not claimed here.

use enxio_core::json::{self, Value};
use enxio_core::sha256::sha256_hex;
use enxio_core::trace::ProofTrace;
use std::fs;
use std::path::{Path, PathBuf};

pub const ISOLATION_CLASS: &str = "directory+policy (kernel namespace enforcement not yet implemented)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleSpec {
    pub id: String,
    pub allowlist: Vec<String>,
    pub egress_ports: Vec<u16>,
    pub max_memory_mb: u64,
    pub max_disk_mb: u64,
    pub cpu_quota_permille: u32,
}

impl CapsuleSpec {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "capsule missing id".to_string())?
            .to_string();
        let mut allowlist = Vec::new();
        if let Some(arr) = v.get("allowlist").and_then(|x| x.as_arr()) {
            for item in arr {
                let s = item
                    .as_str()
                    .ok_or_else(|| "capsule allowlist entries must be strings".to_string())?;
                allowlist.push(s.to_string());
            }
        } else if v.get("allowlist").is_some() {
            return Err("capsule allowlist must be an array".to_string());
        }
        let mut egress_ports = Vec::new();
        if let Some(arr) = v.get("egress_ports").and_then(|x| x.as_arr()) {
            for item in arr {
                let p = item
                    .as_u64()
                    .ok_or_else(|| "capsule egress_ports must be integers".to_string())?;
                if p == 0 || p > 65535 {
                    return Err(format!("capsule egress port out of range: {}", p));
                }
                egress_ports.push(p as u16);
            }
        } else if v.get("egress_ports").is_some() {
            return Err("capsule egress_ports must be an array".to_string());
        }
        let max_memory_mb = v
            .get("max_memory_mb")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| "capsule missing integer max_memory_mb".to_string())?;
        let max_disk_mb = v
            .get("max_disk_mb")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| "capsule missing integer max_disk_mb".to_string())?;
        let cpu_quota_permille = v
            .get("cpu_quota_permille")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| "capsule missing integer cpu_quota_permille".to_string())?;
        if cpu_quota_permille > u32::MAX as u64 {
            return Err("cpu_quota_permille out of range".to_string());
        }
        Ok(CapsuleSpec {
            id,
            allowlist,
            egress_ports,
            max_memory_mb,
            max_disk_mb,
            cpu_quota_permille: cpu_quota_permille as u32,
        })
    }

    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("id", Value::Str(self.id.clone())),
            (
                "allowlist",
                Value::Arr(self.allowlist.iter().map(|h| Value::Str(h.clone())).collect()),
            ),
            (
                "egress_ports",
                Value::Arr(
                    self.egress_ports
                        .iter()
                        .map(|p| Value::Int(*p as i64))
                        .collect(),
                ),
            ),
            ("max_memory_mb", Value::Int(self.max_memory_mb as i64)),
            ("max_disk_mb", Value::Int(self.max_disk_mb as i64)),
            (
                "cpu_quota_permille",
                Value::Int(self.cpu_quota_permille as i64),
            ),
        ])
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if self.id.trim().is_empty() {
            errors.push("capsule id must not be empty (hint: use a slug like \"web-api\")".to_string());
        }
        if !self
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            errors.push(format!(
                "capsule id {:?} must be lowercase ascii, digits, '-' or '_' (hint: try \"web-api\")",
                self.id
            ));
        }
        for entry in &self.allowlist {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                errors.push("capsule allowlist contains an empty entry".to_string());
                continue;
            }
            if trimmed == "*" || trimmed == "*.*" {
                errors.push("capsule allowlist must not contain wildcard '*' (hint: list explicit hosts or use a '*.example.com' suffix)".to_string());
                continue;
            }
            if trimmed.contains(char::is_whitespace) {
                errors.push(format!("capsule allowlist entry {:?} contains whitespace (hint: one host per entry)", entry));
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("*.") {
                if rest.is_empty() || rest.starts_with('.') || rest.contains('*') {
                    errors.push(format!("invalid wildcard allowlist entry {:?} (hint: use '*.example.com' with no other wildcard)", entry));
                }
            } else if trimmed.contains('*') {
                errors.push(format!(
                    "allowlist entry {:?} may only use a leading '*.' wildcard (hint: e.g. '*.example.com')",
                    entry
                ));
            }
        }
        if self.max_memory_mb == 0 {
            errors.push("max_memory_mb must be > 0 (hint: set a positive integer in MB, e.g. 512)".to_string());
        }
        if self.max_disk_mb == 0 {
            errors.push("max_disk_mb must be > 0 (hint: set a positive integer in MB, e.g. 1024)".to_string());
        }
        if self.cpu_quota_permille == 0 || self.cpu_quota_permille > 1000 {
            errors.push("cpu_quota_permille must be in 1..=1000 (hint: 1000 = one full CPU)".to_string());
        }
        errors
    }

    pub fn canonical_json(&self) -> String {
        json::stringify(&self.to_json())
    }

    pub fn fingerprint(&self) -> String {
        sha256_hex(self.canonical_json().as_bytes())[..16].to_string()
    }

    /// Default-deny host allowlist evaluation. Exact host or `*.suffix` match.
    pub fn network_allowed(&self, host: &str) -> bool {
        let host = host.trim().to_ascii_lowercase();
        if host.is_empty() {
            return false;
        }
        for entry in &self.allowlist {
            let e = entry.trim().to_ascii_lowercase();
            if e.is_empty() || e == "*" {
                continue;
            }
            if let Some(suffix) = e.strip_prefix("*.") {
                if let Some(stripped) = host.strip_suffix(suffix) {
                    if stripped.ends_with('.') && stripped.len() > 1 {
                        return true;
                    }
                }
            } else if host == e {
                return true;
            }
        }
        false
    }

    pub fn port_allowed(&self, port: u16) -> bool {
        self.egress_ports.contains(&port)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleInstance {
    pub root: PathBuf,
    pub policy_path: PathBuf,
    pub audit_path: PathBuf,
    pub work_dir: PathBuf,
    pub fingerprint: String,
    pub audit_hash: String,
}

pub fn append_audit(path: &Path, event: &str, detail: &str) -> Result<(ProofTrace, String), String> {
    let mut trace = if path.exists() {
        let text = fs::read_to_string(path).map_err(|e| format!("read audit: {}", e))?;
        let t = ProofTrace::from_text(&text)?;
        t.verify()?;
        t
    } else {
        ProofTrace::new()
    };
    let hash = trace.append(event, detail);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create audit dir: {}", e))?;
    }
    fs::write(path, trace.to_text()).map_err(|e| format!("write audit: {}", e))?;
    Ok((trace, hash))
}

pub fn materialize(spec: &CapsuleSpec, root: &Path) -> Result<CapsuleInstance, String> {
    let errors = spec.validate();
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    let fingerprint = spec.fingerprint();
    let cap_root = root.join("capsules").join(&fingerprint);
    let work_dir = cap_root.join("work");
    fs::create_dir_all(&work_dir).map_err(|e| format!("create capsule dir: {}", e))?;
    let policy = Value::obj(vec![
        ("spec", spec.to_json()),
        ("fingerprint", Value::Str(fingerprint.clone())),
        ("isolation", Value::Str(ISOLATION_CLASS.to_string())),
        ("network_default", Value::Str("deny".to_string())),
    ]);
    let policy_path = cap_root.join("policy.json");
    fs::write(&policy_path, format!("{}\n", json::stringify(&policy)))
        .map_err(|e| format!("write policy: {}", e))?;
    let audit_path = cap_root.join("audit.trace");
    let detail = format!("id={};fingerprint={};isolation=directory+policy", spec.id, fingerprint);
    let (_, audit_hash) = append_audit(&audit_path, "materialize", &detail)?;
    Ok(CapsuleInstance {
        root: cap_root,
        policy_path,
        audit_path,
        work_dir,
        fingerprint,
        audit_hash,
    })
}

/// Canonical descriptive policy plan for a capsule spec: allowlist, egress ports,
/// limits, isolation class, default-deny network policy, optional checks, and a
/// `policy_hash` (SHA-256 of the canonical body). Nothing is executed.
pub fn plan_json(spec: &CapsuleSpec, checks: &[(String, bool)]) -> Value {
    let check_items: Vec<Value> = checks
        .iter()
        .map(|(target, allowed)| {
            Value::obj(vec![
                ("allowed", Value::Bool(*allowed)),
                ("target", Value::Str(target.clone())),
            ])
        })
        .collect();
    let body = Value::obj(vec![
        (
            "allowlist",
            Value::Arr(spec.allowlist.iter().map(|h| Value::Str(h.clone())).collect()),
        ),
        ("checks", Value::Arr(check_items)),
        ("claim_class", Value::Str("SIMULATION".to_string())),
        ("cpu_quota_permille", Value::Int(spec.cpu_quota_permille as i64)),
        (
            "egress_ports",
            Value::Arr(spec.egress_ports.iter().map(|p| Value::Int(*p as i64)).collect()),
        ),
        ("fingerprint", Value::Str(spec.fingerprint())),
        ("id", Value::Str(spec.id.clone())),
        ("isolation", Value::Str(ISOLATION_CLASS.to_string())),
        ("max_disk_mb", Value::Int(spec.max_disk_mb as i64)),
        ("max_memory_mb", Value::Int(spec.max_memory_mb as i64)),
        ("network_default", Value::Str("deny".to_string())),
        (
            "reality",
            Value::Str("SIMULATION (descriptive policy plan; nothing runs)".to_string()),
        ),
    ]);
    let policy_hash = sha256_hex(json::stringify(&body).as_bytes());
    let mut pairs = match body {
        Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    pairs.push(("policy_hash".to_string(), Value::Str(policy_hash)));
    Value::Obj(pairs.into_iter().collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleVerification {
    pub spec_id: String,
    pub fingerprint: String,
    pub isolation: String,
    pub network_default: String,
    pub audit_records: usize,
    pub audit_head: String,
    pub capsule_hash: String,
}

impl CapsuleVerification {
    fn body_json(&self) -> Value {
        Value::obj(vec![
            ("audit_head", Value::Str(self.audit_head.clone())),
            ("audit_records", Value::Int(self.audit_records as i64)),
            ("fingerprint", Value::Str(self.fingerprint.clone())),
            ("fingerprint_ok", Value::Bool(true)),
            ("isolation", Value::Str(self.isolation.clone())),
            ("network_default", Value::Str(self.network_default.clone())),
            ("reality", Value::Str("SIMULATION (descriptive policy check; no network, no secrets)".to_string())),
            ("spec_id", Value::Str(self.spec_id.clone())),
            ("work_dir", Value::Bool(true)),
        ])
    }

    pub fn to_json(&self) -> Value {
        let mut pairs = match self.body_json() {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("capsule_hash".to_string(), Value::Str(self.capsule_hash.clone())));
        Value::Obj(pairs.into_iter().collect())
    }

    pub fn render(&self, root: &str) -> String {
        let mut out = String::new();
        out.push_str("CAPSULE VERIFY\n");
        out.push_str(&format!("root: {}\n", root));
        out.push_str(&format!("spec_id: {}\n", self.spec_id));
        out.push_str(&format!("fingerprint: {}\n", self.fingerprint));
        out.push_str("fingerprint_ok: true\n");
        out.push_str(&format!("isolation: {}\n", self.isolation));
        out.push_str(&format!("network_default: {}\n", self.network_default));
        out.push_str("work_dir: present\n");
        out.push_str(&format!(
            "audit: OK records={} head={}\n",
            self.audit_records, self.audit_head
        ));
        out.push_str("reality: SIMULATION (descriptive policy check; no network, no secrets)\n");
        out.push_str(&format!("capsule_hash: {}\n", self.capsule_hash));
        out
    }
}

/// Verify a materialized capsule directory: policy fingerprint, isolation class,
/// default-deny network policy, work dir, and the audit proof trace chain.
pub fn verify_materialized(cap_root: &Path) -> Result<CapsuleVerification, String> {
    let policy_path = cap_root.join("policy.json");
    let text = fs::read_to_string(&policy_path).map_err(|e| {
        format!(
            "read {}: {} (hint: pass the capsule root dir printed by capsule materialize)",
            policy_path.display(),
            e
        )
    })?;
    let policy = json::parse(&text)
        .map_err(|e| format!("parse {}: {} (hint: policy.json must be valid integer-only JSON)", policy_path.display(), e))?;
    let spec_v = policy
        .get("spec")
        .ok_or_else(|| "policy.json missing spec (hint: re-run capsule materialize)".to_string())?;
    let spec = CapsuleSpec::from_json(spec_v)?;
    let errors = spec.validate();
    if !errors.is_empty() {
        return Err(format!("invalid capsule spec: {}", errors.join("; ")));
    }
    let stored_fp = policy
        .get("fingerprint")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let recomputed = spec.fingerprint();
    if stored_fp != recomputed {
        return Err(format!(
            "fingerprint mismatch: policy={} recomputed={} (hint: policy.json was modified; re-materialize the capsule)",
            stored_fp, recomputed
        ));
    }
    let isolation = policy
        .get("isolation")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if isolation != ISOLATION_CLASS {
        return Err(format!(
            "unexpected isolation class {:?} (hint: re-materialize with this version)",
            isolation
        ));
    }
    let network_default = policy
        .get("network_default")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if network_default != "deny" {
        return Err(format!(
            "network_default must be deny, found {:?} (hint: default-deny is mandatory)",
            network_default
        ));
    }
    let work_dir = cap_root.join("work");
    if !work_dir.is_dir() {
        return Err(format!(
            "work dir missing at {} (hint: capsule is incomplete; re-materialize)",
            work_dir.display()
        ));
    }
    let audit_path = cap_root.join("audit.trace");
    let audit_text = fs::read_to_string(&audit_path).map_err(|e| {
        format!(
            "read {}: {} (hint: audit trace is required for a materialized capsule)",
            audit_path.display(),
            e
        )
    })?;
    let trace = ProofTrace::from_text(&audit_text).map_err(|e| format!("audit trace: {}", e))?;
    trace.verify().map_err(|e| format!("audit trace invalid: {}", e))?;
    let expected = format!("fingerprint={}", recomputed);
    if !trace
        .records
        .iter()
        .any(|r| r.kind == "materialize" && r.payload.contains(&expected))
    {
        return Err(format!(
            "audit trace has no materialize record for {} (hint: re-materialize the capsule)",
            recomputed
        ));
    }
    let mut v = CapsuleVerification {
        spec_id: spec.id.clone(),
        fingerprint: recomputed,
        isolation,
        network_default,
        audit_records: trace.records.len(),
        audit_head: trace.head(),
        capsule_hash: String::new(),
    };
    v.capsule_hash = sha256_hex(json::stringify(&v.body_json()).as_bytes());
    Ok(v)
}

pub const NET_NONE_ISOLATION: &str =
    "directory+policy + user+net namespace (unshare -rn; no cgroup/mount/pid isolation)";
pub const NET_NONE_LABEL: &str =
    "linux user+net namespace via unshare -rn (loopback only; other namespaces not isolated)";
pub const NET_HOST_LABEL: &str =
    "none (default-deny is declarative policy only; not kernel-enforced)";

fn probe_net_none_path() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        let path = find_in_path("unshare")
            .ok_or_else(|| "`unshare` not found in PATH".to_string())?;
        let probe = std::process::Command::new(&path)
            .args(["-rn", "--", "true"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        match probe {
            Ok(st) if st.success() => Ok(path),
            Ok(_) => Err(
                "`unshare -rn` failed (unprivileged user namespaces disabled on this kernel)"
                    .to_string(),
            ),
            Err(e) => Err(format!("spawn unshare: {}", e)),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("--net-none is only supported on Linux".to_string())
    }
}

/// Probe whether the opt-in Linux network namespace (`capsule run --net-none`) works here.
pub fn net_none_probe() -> Result<(), String> {
    probe_net_none_path().map(|_| ())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleCapabilities {
    pub os: String,
    pub isolation: String,
    pub env_scrub: bool,
    pub net_none_available: bool,
    pub net_none_detail: String,
    pub cgroups: bool,
    pub mount_pid_namespaces: bool,
    pub windows_job_objects: bool,
    pub capabilities_hash: String,
}

impl CapsuleCapabilities {
    fn body_json(&self) -> Value {
        Value::obj(vec![
            ("cgroups", Value::Bool(self.cgroups)),
            ("env_scrub", Value::Bool(self.env_scrub)),
            ("isolation", Value::Str(self.isolation.clone())),
            (
                "mount_pid_namespaces",
                Value::Bool(self.mount_pid_namespaces),
            ),
            ("net_none_available", Value::Bool(self.net_none_available)),
            ("net_none_detail", Value::Str(self.net_none_detail.clone())),
            ("os", Value::Str(self.os.clone())),
            (
                "reality",
                Value::Str("CAPABILITY PROBE (local machine; no network, no secrets)".to_string()),
            ),
            ("windows_job_objects", Value::Bool(self.windows_job_objects)),
        ])
    }

    pub fn to_json(&self) -> Value {
        let mut pairs = match self.body_json() {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push((
            "capabilities_hash".to_string(),
            Value::Str(self.capabilities_hash.clone()),
        ));
        Value::Obj(pairs.into_iter().collect())
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("CAPSULE CAPABILITIES\n");
        out.push_str(&format!("os: {}\n", self.os));
        out.push_str(&format!("isolation: {}\n", self.isolation));
        out.push_str(&format!(
            "env_scrub: {}\n",
            if self.env_scrub { "available" } else { "unavailable" }
        ));
        out.push_str(&format!("net_none: {}\n", self.net_none_detail));
        out.push_str(&format!(
            "cgroups: {}\n",
            if self.cgroups { "available" } else { "not implemented" }
        ));
        out.push_str(&format!(
            "mount_pid_namespaces: {}\n",
            if self.mount_pid_namespaces { "available" } else { "not implemented" }
        ));
        out.push_str(&format!(
            "windows_job_objects: {}\n",
            if self.windows_job_objects { "available" } else { "not implemented" }
        ));
        out.push_str("reality: CAPABILITY PROBE (local machine; no network, no secrets)\n");
        out.push_str(&format!("capabilities_hash: {}\n", self.capabilities_hash));
        out
    }
}

/// Probe the local isolation capability matrix honestly (no network, no secrets).
pub fn probe_capabilities() -> CapsuleCapabilities {
    let (net_none_available, net_none_detail) = match net_none_probe() {
        Ok(()) => (true, "available (unshare -rn probe OK)".to_string()),
        Err(reason) => (false, format!("unavailable: {}", reason)),
    };
    let mut caps = CapsuleCapabilities {
        os: std::env::consts::OS.to_string(),
        isolation: ISOLATION_CLASS.to_string(),
        env_scrub: true,
        net_none_available,
        net_none_detail,
        cgroups: false,
        mount_pid_namespaces: false,
        windows_job_objects: false,
        capabilities_hash: String::new(),
    };
    caps.capabilities_hash = sha256_hex(json::stringify(&caps.body_json()).as_bytes());
    caps
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapsuleRun {
    pub spec_id: String,
    pub fingerprint: String,
    pub program: String,
    pub work_dir: PathBuf,
    pub exit_code: i32,
    pub isolation: String,
    pub network_isolation: String,
    pub audit_records: usize,
    pub audit_head: String,
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Run a command inside a materialized capsule's `work/` directory with a scrubbed
/// environment (PATH/HOME/TMPDIR + ENXIO_CAPSULE handles only) and hash-chained
/// audit records (`exec-start`, `exec-exit`). Isolation is directory+policy only;
/// no kernel namespaces or network enforcement are claimed.
pub fn run_in_capsule(
    cap_root: &Path,
    program: &str,
    args: &[String],
) -> Result<(CapsuleRun, i32), String> {
    run_in_capsule_with(cap_root, program, args, false)
}

/// Same as [`run_in_capsule`], with an opt-in Linux network namespace (`--net-none`,
/// implemented via `unshare -rn`). When `net_none` is requested the capability is
/// probed first; unavailable namespaces fail with a hint and nothing runs.
pub fn run_in_capsule_with(
    cap_root: &Path,
    program: &str,
    args: &[String],
    net_none: bool,
) -> Result<(CapsuleRun, i32), String> {
    let v = verify_materialized(cap_root)?;
    let work_dir = cap_root.join("work");
    let audit_path = cap_root.join("audit.trace");
    let prog_name = Path::new(program)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| program.to_string());
    let unshare_path: Option<PathBuf> = if net_none {
        match probe_net_none_path() {
            Ok(path) => Some(path),
            Err(reason) => {
                return Err(format!(
                    "network namespace unavailable: {} (hint: install util-linux / enable unprivileged user namespaces, or run without --net-none)",
                    reason
                ))
            }
        }
    } else {
        None
    };
    let payload = if net_none {
        format!(
            "id={};program={};fingerprint={};isolation=net=none",
            v.spec_id, prog_name, v.fingerprint
        )
    } else {
        format!(
            "id={};program={};fingerprint={}",
            v.spec_id, prog_name, v.fingerprint
        )
    };
    append_audit(&audit_path, "exec-start", &payload)?;
    let mut cmd = if let Some(up) = &unshare_path {
        let mut c = std::process::Command::new(up);
        c.arg("-rn").arg("--").arg(program).args(args);
        c
    } else {
        let mut c = std::process::Command::new(program);
        c.args(args);
        c
    };
    cmd.current_dir(&work_dir).env_clear();
    if let Ok(path) = std::env::var("PATH") {
        cmd.env("PATH", path);
    }
    #[cfg(windows)]
    {
        for key in ["SystemRoot", "ComSpec", "PATHEXT", "WINDIR"] {
            if let Ok(val) = std::env::var(key) {
                cmd.env(key, val);
            }
        }
    }
    cmd.env("HOME", &work_dir)
        .env("TMPDIR", &work_dir)
        .env("TEMP", &work_dir)
        .env("TMP", &work_dir)
        .env("ENXIO_CAPSULE", &v.spec_id)
        .env("ENXIO_CAPSULE_FINGERPRINT", &v.fingerprint);
    let status = match cmd.status() {
        Ok(st) => st,
        Err(e) => {
            let _ = append_audit(&audit_path, "exec-error", "code=spawn-failed");
            return Err(format!(
                "spawn {} in capsule: {} (hint: check the program path and permissions)",
                program, e
            ));
        }
    };
    let code = status.code().unwrap_or(1);
    let (trace, head) = append_audit(&audit_path, "exec-exit", &format!("code={}", code))?;
    Ok((
        CapsuleRun {
            spec_id: v.spec_id,
            fingerprint: v.fingerprint,
            program: prog_name,
            work_dir,
            exit_code: code,
            isolation: if net_none {
                NET_NONE_ISOLATION.to_string()
            } else {
                ISOLATION_CLASS.to_string()
            },
            network_isolation: if net_none {
                NET_NONE_LABEL.to_string()
            } else {
                NET_HOST_LABEL.to_string()
            },
            audit_records: trace.records.len(),
            audit_head: head,
        },
        code,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use enxio_core::json::parse;

    fn sample() -> CapsuleSpec {
        CapsuleSpec {
            id: "router-sandbox".to_string(),
            allowlist: vec!["api.example.com".to_string(), "*.internal.example.com".to_string()],
            egress_ports: vec![443, 22],
            max_memory_mb: 512,
            max_disk_mb: 1024,
            cpu_quota_permille: 250,
        }
    }

    #[test]
    fn run_in_capsule_executes_scrubbed_and_audits() {
        let root = std::env::temp_dir().join(format!("enxio-capsule-run-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let inst = materialize(&sample(), &root).unwrap();
        std::env::set_var("ENXIO_TEST_SECRET_LEAK", "must-not-pass");
        #[cfg(unix)]
        let (run, code) = run_in_capsule(
            &inst.root,
            "sh",
            &["-c".to_string(), "echo hi > marker.txt; env > env.txt".to_string()],
        )
        .unwrap();
        #[cfg(windows)]
        let (run, code) = run_in_capsule(
            &inst.root,
            "cmd",
            &["/C".to_string(), "echo hi> marker.txt & set > env.txt".to_string()],
        )
        .unwrap();
        std::env::remove_var("ENXIO_TEST_SECRET_LEAK");
        assert_eq!(code, 0);
        assert_eq!(run.exit_code, 0);
        assert_eq!(run.network_isolation, NET_HOST_LABEL);
        assert_eq!(run.isolation, ISOLATION_CLASS);
        assert!(inst.work_dir.join("marker.txt").exists());
        let env_text = fs::read_to_string(inst.work_dir.join("env.txt")).unwrap();
        assert!(env_text.contains("ENXIO_CAPSULE=router-sandbox"));
        assert!(env_text.contains(&format!("ENXIO_CAPSULE_FINGERPRINT={}", inst.fingerprint)));
        assert!(!env_text.contains("ENXIO_TEST_SECRET_LEAK"));
        assert!(!env_text.contains("must-not-pass"));
        assert_eq!(run.audit_records, 3);
        let trace = ProofTrace::from_text(&fs::read_to_string(&inst.audit_path).unwrap()).unwrap();
        trace.verify().unwrap();
        assert_eq!(trace.records[1].kind, "exec-start");
        assert_eq!(trace.records[2].kind, "exec-exit");
        assert_eq!(trace.records[2].payload, "code=0");
        let v = verify_materialized(&inst.root).unwrap();
        assert_eq!(v.audit_records, 3);
        #[cfg(unix)]
        let (bad, bad_code) = run_in_capsule(
            &inst.root,
            "sh",
            &["-c".to_string(), "exit 3".to_string()],
        )
        .unwrap();
        #[cfg(windows)]
        let (bad, bad_code) = run_in_capsule(
            &inst.root,
            "cmd",
            &["/C".to_string(), "exit 3".to_string()],
        )
        .unwrap();
        assert_eq!(bad_code, 3);
        assert_eq!(bad.exit_code, 3);
        assert_eq!(bad.audit_records, 5);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn capabilities_probe_is_honest_and_deterministic() {
        let a = probe_capabilities();
        let b = probe_capabilities();
        assert_eq!(a, b);
        assert_eq!(a.os, std::env::consts::OS);
        assert_eq!(a.isolation, ISOLATION_CLASS);
        assert!(a.env_scrub);
        assert!(!a.cgroups);
        assert!(!a.mount_pid_namespaces);
        assert!(!a.windows_job_objects);
        assert!(a
            .net_none_detail
            .starts_with(if a.net_none_available { "available" } else { "unavailable" }));
        let body = match a.body_json() {
            Value::Obj(m) => Value::Obj(m),
            _ => unreachable!(),
        };
        let expected = sha256_hex(json::stringify(&body).as_bytes());
        assert_eq!(a.capabilities_hash, expected);
        let doc = a.to_json();
        assert_eq!(
            doc.get("capabilities_hash").and_then(|v| v.as_str()),
            Some(a.capabilities_hash.as_str())
        );
        assert_eq!(doc.get("env_scrub"), Some(&Value::Bool(true)));
        assert_eq!(doc.get("cgroups"), Some(&Value::Bool(false)));
        let rendered = a.render();
        assert!(rendered.starts_with("CAPSULE CAPABILITIES\n"));
        assert!(rendered.contains("reality: CAPABILITY PROBE"));
        assert!(rendered.contains(&format!("capabilities_hash: {}\n", a.capabilities_hash)));
    }

    #[test]
    fn run_in_capsule_net_none_is_honest() {
        let root = std::env::temp_dir().join(format!("enxio-capsule-netnone-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let inst = materialize(&sample(), &root).unwrap();
        #[cfg(target_os = "linux")]
        {
            let probe = std::process::Command::new("unshare").args(["-rn", "--", "true"]).status();
            let avail = matches!(probe, Ok(s) if s.success());
            let res = run_in_capsule_with(
                &inst.root,
                "sh",
                &["-c".to_string(), "echo net > net.txt".to_string()],
                true,
            );
            if avail {
                let (run, code) = res.unwrap();
                assert_eq!(code, 0);
                assert!(inst.work_dir.join("net.txt").exists());
                assert_eq!(run.network_isolation, NET_NONE_LABEL);
                assert_eq!(run.isolation, NET_NONE_ISOLATION);
                assert_eq!(run.audit_records, 3);
                let trace = ProofTrace::from_text(&fs::read_to_string(&inst.audit_path).unwrap()).unwrap();
                assert!(trace.records[1].payload.contains("isolation=net=none"));
                assert_eq!(trace.records[2].payload, "code=0");
            } else {
                let err = res.unwrap_err();
                assert!(err.contains("network namespace unavailable"));
                let trace = ProofTrace::from_text(&fs::read_to_string(&inst.audit_path).unwrap()).unwrap();
                assert_eq!(trace.records.len(), 1);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let err = run_in_capsule_with(&inst.root, "sh", &[], true).unwrap_err();
            assert!(err.contains("only supported on Linux"));
            let trace = ProofTrace::from_text(&fs::read_to_string(&inst.audit_path).unwrap()).unwrap();
            assert_eq!(trace.records.len(), 1);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn plan_json_is_deterministic() {
        let spec = sample();
        let checks = vec![
            ("host:api.example.com".to_string(), spec.network_allowed("api.example.com")),
            ("host:evil.example.com".to_string(), spec.network_allowed("evil.example.com")),
            ("port:443".to_string(), spec.port_allowed(443)),
            ("port:80".to_string(), spec.port_allowed(80)),
        ];
        let a = plan_json(&spec, &checks);
        let b = plan_json(&spec, &checks);
        assert_eq!(a, b);
        let hash = a.get("policy_hash").and_then(|x| x.as_str()).unwrap();
        assert_eq!(hash.len(), 64);
        assert_eq!(a.get("fingerprint").and_then(|x| x.as_str()), Some(spec.fingerprint().as_str()));
        assert_eq!(a.get("network_default").and_then(|x| x.as_str()), Some("deny"));
        assert_eq!(a.get("claim_class").and_then(|x| x.as_str()), Some("SIMULATION"));
        let items = a.get("checks").and_then(|x| x.as_arr()).unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].get("allowed").and_then(|x| x.as_bool()), Some(true));
        assert_eq!(items[1].get("allowed").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(items[2].get("allowed").and_then(|x| x.as_bool()), Some(true));
        assert_eq!(items[3].get("allowed").and_then(|x| x.as_bool()), Some(false));
        let c = plan_json(&spec, &[]);
        assert_ne!(
            hash,
            c.get("policy_hash").and_then(|x| x.as_str()).unwrap()
        );
        let mut other = sample();
        other.allowlist.push("extra.example.com".to_string());
        let d = plan_json(&other, &checks);
        assert_ne!(hash, d.get("policy_hash").and_then(|x| x.as_str()).unwrap());
    }

    #[test]
    fn verify_materialized_roundtrip() {
        let root = std::env::temp_dir().join(format!("enxio-capsule-verify-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let spec = sample();
        let inst = materialize(&spec, &root).unwrap();
        let v = verify_materialized(&inst.root).unwrap();
        assert_eq!(v.spec_id, "router-sandbox");
        assert_eq!(v.fingerprint, spec.fingerprint());
        assert_eq!(v.network_default, "deny");
        assert_eq!(v.audit_records, 1);
        assert_eq!(v.audit_head, inst.audit_hash);
        assert_eq!(v.capsule_hash.len(), 64);
        let j = v.to_json();
        assert_eq!(j.get("fingerprint_ok").and_then(|x| x.as_bool()), Some(true));
        assert_eq!(j.get("capsule_hash").and_then(|x| x.as_str()), Some(v.capsule_hash.as_str()));
        assert!(v.render("x").contains("CAPSULE VERIFY"));
        let policy = fs::read_to_string(&inst.policy_path).unwrap();
        fs::write(&inst.policy_path, policy.replace("router-sandbox", "router-sandbox2")).unwrap();
        assert!(verify_materialized(&inst.root).unwrap_err().contains("fingerprint mismatch"));
        fs::write(&inst.policy_path, policy.replace("\"network_default\":\"deny\"", "\"network_default\":\"allow\"")).unwrap();
        assert!(verify_materialized(&inst.root).unwrap_err().contains("network_default must be deny"));
        fs::write(&inst.policy_path, &policy).unwrap();
        fs::write(&inst.audit_path, "tampered\n").unwrap();
        assert!(verify_materialized(&inst.root).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn allowlist_default_deny() {
        let c = sample();
        assert!(c.network_allowed("api.example.com"));
        assert!(c.network_allowed("API.Example.com"));
        assert!(c.network_allowed("node1.internal.example.com"));
        assert!(!c.network_allowed("internal.example.com"));
        assert!(!c.network_allowed("evil.example.com"));
        assert!(!c.network_allowed(""));
        assert!(c.port_allowed(443));
        assert!(!c.port_allowed(80));
    }

    #[test]
    fn wildcard_all_is_rejected() {
        let mut c = sample();
        c.allowlist.push("*".to_string());
        c.allowlist.push("foo*bar.com".to_string());
        let errs = c.validate();
        assert!(errs.iter().any(|e| e.contains("wildcard '*'")));
        assert!(errs.iter().any(|e| e.contains("leading '*.'")));
    }

    #[test]
    fn validation_bounds() {
        let mut c = sample();
        c.id = "Bad Id".to_string();
        c.max_memory_mb = 0;
        c.cpu_quota_permille = 1001;
        let errs = c.validate();
        assert!(errs.iter().any(|e| e.contains("lowercase")));
        assert!(errs.iter().any(|e| e.contains("max_memory_mb")));
        assert!(errs.iter().any(|e| e.contains("cpu_quota_permille")));
    }

    #[test]
    fn json_roundtrip_and_fingerprint() {
        let c = sample();
        let parsed = CapsuleSpec::from_json(&parse(&c.canonical_json()).unwrap()).unwrap();
        assert_eq!(parsed, c);
        assert_eq!(parsed.fingerprint(), c.fingerprint());
        assert_eq!(c.fingerprint().len(), 16);
    }

    #[test]
    fn materialize_and_audit() {
        let c = sample();
        let dir = std::env::temp_dir().join(format!("enxio-capsule-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let inst = materialize(&c, &dir).unwrap();
        assert!(inst.policy_path.exists());
        assert!(inst.work_dir.exists());
        let (trace, hash2) = append_audit(&inst.audit_path, "exec", "echo hello").unwrap();
        assert_ne!(hash2, inst.audit_hash);
        assert!(trace.verify().is_ok());
        assert_eq!(trace.records.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
