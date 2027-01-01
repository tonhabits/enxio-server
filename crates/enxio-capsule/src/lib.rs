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
