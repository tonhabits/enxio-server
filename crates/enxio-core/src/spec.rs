//! Engineered VPS spec engine (Vision 2).
//!
//! Capacity is expressed in GB with a hard vision target cap of 100 TB
//! (100,000 GB) per dimension. Specs are virtual quotas and are always
//! labeled SIMULATION until a physical provider connector measures reality.

use crate::json::{self, Value};
use crate::sha256::sha256_hex;
use std::collections::BTreeMap;

pub const TARGET_TB: u64 = 100;
pub const TARGET_GB: u64 = TARGET_TB * 1000;
pub const BYTES_PER_GB: u64 = 1_000_000_000;
pub const CLAIM_CLASS: &str = "SIMULATION";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capacity {
    pub disk_gb: u64,
    pub ram_gb: u64,
    pub vram_gb: u64,
    pub nvme_gb: u64,
}

impl Capacity {
    pub fn new(disk_gb: u64, ram_gb: u64, vram_gb: u64, nvme_gb: u64) -> Self {
        Capacity {
            disk_gb,
            ram_gb,
            vram_gb,
            nvme_gb,
        }
    }

    pub fn from_json(v: &Value) -> Result<Self, String> {
        let get = |key: &str| -> Result<u64, String> {
            v.get(key)
                .and_then(|x| x.as_u64())
                .ok_or_else(|| format!("capacity missing non-negative integer {}", key))
        };
        Ok(Capacity {
            disk_gb: get("disk_gb")?,
            ram_gb: get("ram_gb")?,
            vram_gb: get("vram_gb")?,
            nvme_gb: get("nvme_gb")?,
        })
    }

    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("disk_gb", Value::Int(self.disk_gb as i64)),
            ("ram_gb", Value::Int(self.ram_gb as i64)),
            ("vram_gb", Value::Int(self.vram_gb as i64)),
            ("nvme_gb", Value::Int(self.nvme_gb as i64)),
        ])
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let dims = [
            ("disk_gb", self.disk_gb),
            ("ram_gb", self.ram_gb),
            ("vram_gb", self.vram_gb),
            ("nvme_gb", self.nvme_gb),
        ];
        for (name, value) in dims {
            if value > TARGET_GB {
                errors.push(format!(
                    "{}={} GB exceeds the {} TB vision target cap ({} GB) (hint: lower the value or split capacity across fleet specs)",
                    name, value, TARGET_TB, TARGET_GB
                ));
            }
        }
        errors
    }

    pub fn quota(&self) -> Capacity {
        Capacity {
            disk_gb: self.disk_gb.min(TARGET_GB),
            ram_gb: self.ram_gb.min(TARGET_GB),
            vram_gb: self.vram_gb.min(TARGET_GB),
            nvme_gb: self.nvme_gb.min(TARGET_GB),
        }
    }

    /// Virtual bytes per dimension: (disk, ram, vram, nvme), saturating.
    pub fn virtual_bytes(&self) -> (u64, u64, u64, u64) {
        let q = self.quota();
        (
            q.disk_gb.saturating_mul(BYTES_PER_GB),
            q.ram_gb.saturating_mul(BYTES_PER_GB),
            q.vram_gb.saturating_mul(BYTES_PER_GB),
            q.nvme_gb.saturating_mul(BYTES_PER_GB),
        )
    }

    pub fn total_gb(&self) -> u64 {
        let q = self.quota();
        q.disk_gb
            .saturating_add(q.ram_gb)
            .saturating_add(q.vram_gb)
            .saturating_add(q.nvme_gb)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsProfile {
    Linux,
    MacOs,
    Windows,
    Custom(String),
}

pub fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == '.')
}

impl OsProfile {
    pub fn from_str(s: &str) -> Result<Self, String> {
        let lower = s.trim();
        if lower == "linux" {
            Ok(OsProfile::Linux)
        } else if lower == "macos" {
            Ok(OsProfile::MacOs)
        } else if lower == "windows" {
            Ok(OsProfile::Windows)
        } else if let Some(rest) = lower.strip_prefix("custom:") {
            let name = rest.trim();
            if name.is_empty() {
                Err("custom OS profile requires a name after 'custom:' (hint: e.g. custom:haiku)".to_string())
            } else if !is_slug(name) {
                Err(format!(
                    "custom OS profile name {:?} must be a lowercase slug (max 64 chars: a-z, 0-9, '-', '_', '.') (hint: e.g. custom:haiku)",
                    name
                ))
            } else {
                Ok(OsProfile::Custom(name.to_string()))
            }
        } else {
            Err(format!(
                "unknown OS profile {:?} (expected linux, macos, windows, or custom:<name>) (hint: use linux, macos, windows, or custom:<slug>)",
                s
            ))
        }
    }

    pub fn as_string(&self) -> String {
        match self {
            OsProfile::Linux => "linux".to_string(),
            OsProfile::MacOs => "macos".to_string(),
            OsProfile::Windows => "windows".to_string(),
            OsProfile::Custom(name) => format!("custom:{}", name),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortSpec {
    pub name: String,
    pub mode: String,
    pub port: u16,
    pub protocol: String,
}

impl PortSpec {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let name = v
            .get("name")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "port missing name (hint: give each port a lowercase slug name)".to_string())?
            .to_string();
        let mode = v
            .get("mode")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("port {} missing mode (hint: use ingress or egress)", name))?
            .to_string();
        let port_raw = v
            .get("port")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| format!("port {} missing integer port (hint: use a number 1..=65535)", name))?;
        if port_raw == 0 || port_raw > 65535 {
            return Err(format!(
                "port {} out of range 1..=65535: {} (hint: use a port between 1 and 65535)",
                name, port_raw
            ));
        }
        let protocol = v
            .get("protocol")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("port {} missing protocol (hint: use tcp or udp)", name))?
            .to_string();
        Ok(PortSpec {
            name,
            mode,
            port: port_raw as u16,
            protocol,
        })
    }

    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("name", Value::Str(self.name.clone())),
            ("mode", Value::Str(self.mode.clone())),
            ("port", Value::Int(self.port as i64)),
            ("protocol", Value::Str(self.protocol.clone())),
        ])
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if self.name.trim().is_empty() {
            errors.push("port name must not be empty (hint: use a slug like \"web-ingress\")".to_string());
        } else if !is_slug(&self.name) {
            errors.push(format!(
                "port name {:?} must be a lowercase slug (max 64 chars: a-z, 0-9, '-', '_', '.') (hint: try \"web-ingress\")",
                self.name
            ));
        }
        if self.mode != "ingress" && self.mode != "egress" {
            errors.push(format!(
                "port {} has invalid mode {:?} (expected ingress or egress) (hint: use ingress for inbound or egress for outbound)",
                self.name, self.mode
            ));
        }
        if self.protocol != "tcp" && self.protocol != "udp" {
            errors.push(format!(
                "port {} has invalid protocol {:?} (expected tcp or udp) (hint: use tcp or udp)",
                self.name, self.protocol
            ));
        }
        errors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpsSpec {
    pub name: String,
    pub capacity: Capacity,
    pub os: OsProfile,
    pub ports: Vec<PortSpec>,
    pub labels: BTreeMap<String, String>,
}

impl VpsSpec {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let name = v
            .get("name")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "spec missing name (hint: add a lowercase slug name like \"edge-sg\")".to_string())?
            .to_string();
        let capacity_v = v
            .get("capacity")
            .ok_or_else(|| "spec missing capacity (hint: add capacity with disk_gb/ram_gb/vram_gb/nvme_gb)".to_string())?;
        let capacity = Capacity::from_json(capacity_v)?;
        let os_str = v
            .get("os")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "spec missing os (hint: use linux, macos, windows, or custom:<slug>)".to_string())?;
        let os = OsProfile::from_str(os_str)?;
        let mut ports = Vec::new();
        if let Some(arr) = v.get("ports").and_then(|x| x.as_arr()) {
            for item in arr {
                ports.push(PortSpec::from_json(item)?);
            }
        } else if v.get("ports").is_some() {
            return Err("spec ports must be an array (hint: use [{\"name\":...,\"mode\":...}])".to_string());
        }
        let mut labels = BTreeMap::new();
        if let Some(map) = v.get("labels").and_then(|x| x.as_obj()) {
            for (k, val) in map {
                let s = val
                    .as_str()
                    .ok_or_else(|| format!("label {} must be a string (hint: quote the label value)", k))?;
                labels.insert(k.clone(), s.to_string());
            }
        } else if v.get("labels").is_some() && !v.get("labels").unwrap().is_null() {
            return Err("spec labels must be an object (hint: use {\"key\":\"value\"})".to_string());
        }
        Ok(VpsSpec {
            name,
            capacity,
            os,
            ports,
            labels,
        })
    }

    pub fn to_json(&self) -> Value {
        let ports: Vec<Value> = self.ports.iter().map(|p| p.to_json()).collect();
        let mut labels = BTreeMap::new();
        for (k, v) in &self.labels {
            labels.insert(k.clone(), Value::Str(v.clone()));
        }
        Value::obj(vec![
            ("name", Value::Str(self.name.clone())),
            ("capacity", self.capacity.to_json()),
            ("os", Value::Str(self.os.as_string())),
            ("ports", Value::Arr(ports)),
            ("labels", Value::Obj(labels)),
        ])
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if self.name.trim().is_empty() {
            errors.push("spec name must not be empty".to_string());
        } else if !is_slug(&self.name) {
            errors.push(format!(
                "spec name {:?} must be a lowercase slug (max 64 chars: a-z, 0-9, '-', '_', '.') (hint: try \"edge-sg\")",
                self.name
            ));
        }
        errors.extend(self.capacity.validate());
        if self.capacity.disk_gb == 0
            && self.capacity.ram_gb == 0
            && self.capacity.vram_gb == 0
            && self.capacity.nvme_gb == 0
        {
            errors.push("spec capacity must set at least one dimension > 0 (hint: set disk_gb, ram_gb, vram_gb, or nvme_gb above 0)".to_string());
        }
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        let mut endpoints: BTreeMap<String, String> = BTreeMap::new();
        for p in &self.ports {
            errors.extend(p.validate());
            if let Some(prev) = seen.insert(p.name.clone(), p.mode.clone()) {
                errors.push(format!(
                    "duplicate port name {:?} ({} vs {}) (hint: give each port a unique name)",
                    p.name, prev, p.mode
                ));
            }
            let key = format!("{}/{}/{}", p.mode, p.protocol, p.port);
            if let Some(prev) = endpoints.insert(key.clone(), p.name.clone()) {
                errors.push(format!(
                    "port conflict: {:?} and {:?} both use {} (hint: change mode, protocol, or port number)",
                    prev, p.name, key
                ));
            }
        }
        for (k, v) in &self.labels {
            if !is_slug(k) {
                errors.push(format!(
                    "label key {:?} must be a lowercase slug (max 64 chars: a-z, 0-9, '-', '_', '.') (hint: try \"region\")",
                    k
                ));
            }
            if v.trim().is_empty() {
                errors.push(format!("label {} must not have an empty value (hint: set a non-empty value)", k));
            }
            if v.len() > 128 || v.chars().any(|c| c.is_control()) {
                errors.push(format!(
                    "label {} value must be <= 128 chars without control characters (hint: shorten the value)",
                    k
                ));
            }
        }
        errors
    }

    pub fn canonical_json(&self) -> String {
        json::stringify(&self.to_json())
    }

    pub fn spec_hash(&self) -> String {
        sha256_hex(self.canonical_json().as_bytes())
    }

    pub fn claim_class(&self) -> &'static str {
        CLAIM_CLASS
    }

    pub fn render(&self) -> String {
        let q = self.capacity.quota();
        let bytes = self.capacity.virtual_bytes();
        let mut out = String::new();
        out.push_str(&format!("name: {}\n", self.name));
        out.push_str(&format!("os: {}\n", self.os.as_string()));
        out.push_str(&format!("claim: {} (virtual quota; no physical capacity claimed)\n", self.claim_class()));
        out.push_str(&format!(
            "capacity: disk={} GB ram={} GB vram={} GB nvme={} GB\n",
            self.capacity.disk_gb,
            self.capacity.ram_gb,
            self.capacity.vram_gb,
            self.capacity.nvme_gb
        ));
        out.push_str(&format!(
            "quota: disk={} GB ram={} GB vram={} GB nvme={} GB (total {} GB)\n",
            q.disk_gb, q.ram_gb, q.vram_gb, q.nvme_gb, self.capacity.total_gb()
        ));
        out.push_str(&format!(
            "virtual_bytes: disk={} ram={} vram={} nvme={}\n",
            bytes.0, bytes.1, bytes.2, bytes.3
        ));
        out.push_str(&format!("ports: {}\n", self.ports.len()));
        for p in &self.ports {
            out.push_str(&format!(
                "  - {} {} {}/{} (custom {})\n",
                p.name,
                p.port,
                p.protocol,
                p.mode,
                if p.mode == "ingress" { "ingress" } else { "egress" }
            ));
        }
        for (k, v) in &self.labels {
            out.push_str(&format!("label: {}={}\n", k, v));
        }
        out.push_str(&format!("spec_hash: {}\n", self.spec_hash()));
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecChange {
    pub field: String,
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecDiff {
    pub from_hash: String,
    pub to_hash: String,
    pub changes: Vec<SpecChange>,
    pub diff_hash: String,
}

impl SpecDiff {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn to_json(&self) -> Value {
        let changes: Vec<Value> = self
            .changes
            .iter()
            .map(|c| {
                Value::obj(vec![
                    ("field", Value::Str(c.field.clone())),
                    ("before", Value::Str(c.before.clone())),
                    ("after", Value::Str(c.after.clone())),
                ])
            })
            .collect();
        Value::obj(vec![
            ("from_hash", Value::Str(self.from_hash.clone())),
            ("to_hash", Value::Str(self.to_hash.clone())),
            ("changes", Value::Arr(changes)),
            ("diff_hash", Value::Str(self.diff_hash.clone())),
        ])
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("SPEC DIFF\n");
        out.push_str(&format!("from_hash: {}\n", self.from_hash));
        out.push_str(&format!("to_hash: {}\n", self.to_hash));
        out.push_str(&format!("changes: {}\n", self.changes.len()));
        for c in &self.changes {
            out.push_str(&format!("- {}: {} -> {}\n", c.field, c.before, c.after));
        }
        out.push_str(&format!("diff_hash: {}\n", self.diff_hash));
        out
    }
}

fn push_change(changes: &mut Vec<SpecChange>, field: &str, before: String, after: String) {
    if before != after {
        changes.push(SpecChange {
            field: field.to_string(),
            before,
            after,
        });
    }
}

fn port_repr(p: &PortSpec) -> String {
    format!("{}:{}/{}", p.mode, p.port, p.protocol)
}

/// Deterministic spec diff: fields in fixed order, ports and labels sorted by name.
pub fn diff_specs(a: &VpsSpec, b: &VpsSpec) -> SpecDiff {
    let mut changes: Vec<SpecChange> = Vec::new();
    push_change(&mut changes, "name", a.name.clone(), b.name.clone());
    push_change(&mut changes, "os", a.os.as_string(), b.os.as_string());
    push_change(
        &mut changes,
        "capacity.disk_gb",
        a.capacity.disk_gb.to_string(),
        b.capacity.disk_gb.to_string(),
    );
    push_change(
        &mut changes,
        "capacity.ram_gb",
        a.capacity.ram_gb.to_string(),
        b.capacity.ram_gb.to_string(),
    );
    push_change(
        &mut changes,
        "capacity.vram_gb",
        a.capacity.vram_gb.to_string(),
        b.capacity.vram_gb.to_string(),
    );
    push_change(
        &mut changes,
        "capacity.nvme_gb",
        a.capacity.nvme_gb.to_string(),
        b.capacity.nvme_gb.to_string(),
    );

    let mut port_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for p in &a.ports {
        port_names.insert(p.name.clone());
    }
    for p in &b.ports {
        port_names.insert(p.name.clone());
    }
    for name in port_names {
        let pa = a.ports.iter().find(|p| p.name == name);
        let pb = b.ports.iter().find(|p| p.name == name);
        match (pa, pb) {
            (Some(x), Some(y)) => push_change(
                &mut changes,
                &format!("port.{}", name),
                port_repr(x),
                port_repr(y),
            ),
            (Some(x), None) => changes.push(SpecChange {
                field: format!("port.{}", name),
                before: port_repr(x),
                after: "removed".to_string(),
            }),
            (None, Some(y)) => changes.push(SpecChange {
                field: format!("port.{}", name),
                before: "added".to_string(),
                after: port_repr(y),
            }),
            (None, None) => {}
        }
    }

    let mut label_keys: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for k in a.labels.keys() {
        label_keys.insert(k.clone());
    }
    for k in b.labels.keys() {
        label_keys.insert(k.clone());
    }
    for k in label_keys {
        let va = a.labels.get(&k);
        let vb = b.labels.get(&k);
        match (va, vb) {
            (Some(x), Some(y)) => push_change(
                &mut changes,
                &format!("label.{}", k),
                x.clone(),
                y.clone(),
            ),
            (Some(x), None) => changes.push(SpecChange {
                field: format!("label.{}", k),
                before: x.clone(),
                after: "removed".to_string(),
            }),
            (None, Some(y)) => changes.push(SpecChange {
                field: format!("label.{}", k),
                before: "added".to_string(),
                after: y.clone(),
            }),
            (None, None) => {}
        }
    }

    let from_hash = a.spec_hash();
    let to_hash = b.spec_hash();
    let changes_json: Vec<Value> = changes
        .iter()
        .map(|c| {
            Value::obj(vec![
                ("field", Value::Str(c.field.clone())),
                ("before", Value::Str(c.before.clone())),
                ("after", Value::Str(c.after.clone())),
            ])
        })
        .collect();
    let canonical = json::stringify(&Value::obj(vec![
        ("from_hash", Value::Str(from_hash.clone())),
        ("to_hash", Value::Str(to_hash.clone())),
        ("changes", Value::Arr(changes_json)),
    ]));
    let diff_hash = sha256_hex(canonical.as_bytes());
    SpecDiff {
        from_hash,
        to_hash,
        changes,
        diff_hash,
    }
}

/// Parse either a single spec object or a fleet manifest `{ "specs": [ ... ] }`.
pub fn parse_specs(v: &Value) -> Result<Vec<VpsSpec>, String> {
    if let Some(arr) = v.get("specs").and_then(|x| x.as_arr()) {
        if arr.is_empty() {
            return Err("fleet manifest has an empty specs array (hint: add at least one spec object)".to_string());
        }
        let mut specs = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for item in arr {
            let spec = VpsSpec::from_json(item)?;
            if seen.contains(&spec.name) {
                return Err(format!(
                    "fleet manifest has duplicate spec name {:?} (hint: give each spec a unique name)",
                    spec.name
                ));
            }
            seen.push(spec.name.clone());
            specs.push(spec);
        }
        Ok(specs)
    } else if v.get("specs").is_some() {
        Err("fleet manifest 'specs' must be an array".to_string())
    } else {
        Ok(vec![VpsSpec::from_json(v)?])
    }
}

/// Deterministic synthetic fleet for large-fleet benchmarks (Q19).
/// Produces `count` valid specs (varying capacity, OS profile, ports, labels).
pub fn bench_specs(count: usize) -> Vec<VpsSpec> {
    let os_cycle = ["linux", "windows", "macos", "custom:bench-os"];
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let iu = i as u64;
        let capacity = Capacity::new(
            500 + (iu * 137) % 900,
            2 + (iu * 7) % 62,
            (iu * 3) % 48,
            5 + (iu * 11) % 400,
        );
        let os = OsProfile::from_str(os_cycle[i % os_cycle.len()]).unwrap_or(OsProfile::Linux);
        let ports = vec![
            PortSpec {
                name: "web-ingress".to_string(),
                mode: "ingress".to_string(),
                port: 443 + (i % 5) as u16,
                protocol: "tcp".to_string(),
            },
            PortSpec {
                name: "api-egress".to_string(),
                mode: "egress".to_string(),
                port: 8443,
                protocol: "tcp".to_string(),
            },
        ];
        let mut labels = BTreeMap::new();
        labels.insert("reality".to_string(), "simulation".to_string());
        labels.insert("tier".to_string(), format!("t{}", i % 4));
        out.push(VpsSpec {
            name: format!("bench-node-{:03}", i),
            capacity,
            os,
            ports,
            labels,
        });
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStep {
    pub action: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecPlan {
    pub spec_name: String,
    pub spec_hash: String,
    pub os: String,
    pub steps: Vec<PlanStep>,
    pub plan_hash: String,
}

impl SpecPlan {
    fn body_json(&self) -> Value {
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(|st| {
                Value::obj(vec![
                    ("action", Value::Str(st.action.clone())),
                    ("detail", Value::Str(st.detail.clone())),
                    ("executed", Value::Bool(false)),
                ])
            })
            .collect();
        Value::obj(vec![
            ("claim_class", Value::Str(CLAIM_CLASS.to_string())),
            ("executed", Value::Bool(false)),
            ("os", Value::Str(self.os.clone())),
            ("reality", Value::Str("SIMULATION (descriptive plan; nothing is provisioned)".to_string())),
            ("spec_hash", Value::Str(self.spec_hash.clone())),
            ("spec_name", Value::Str(self.spec_name.clone())),
            ("steps", Value::Arr(steps)),
        ])
    }

    pub fn to_json(&self) -> Value {
        let mut pairs = match self.body_json() {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("plan_hash".to_string(), Value::Str(self.plan_hash.clone())));
        Value::Obj(pairs.into_iter().collect())
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("PROVISION PLAN\n");
        out.push_str(&format!("spec: {} (os={})\n", self.spec_name, self.os));
        out.push_str(&format!("spec_hash: {}\n", self.spec_hash));
        out.push_str("executed: false (descriptive plan; nothing is provisioned)\n");
        for st in &self.steps {
            out.push_str(&format!("step: {} {}\n", st.action, st.detail));
        }
        out.push_str("reality: SIMULATION (descriptive plan; no network, no secrets)\n");
        out.push_str(&format!("plan_hash: {}\n", self.plan_hash));
        out
    }
}

/// Deterministic descriptive provisioning plan for an Engineered VPS spec.
/// Nothing is executed; every step carries `executed=false`.
pub fn plan_spec(spec: &VpsSpec) -> SpecPlan {
    let mut steps = Vec::new();
    let cap = &spec.capacity;
    for (action, value) in [
        ("allocate-disk", cap.disk_gb),
        ("allocate-ram", cap.ram_gb),
        ("allocate-vram", cap.vram_gb),
        ("allocate-nvme", cap.nvme_gb),
    ] {
        steps.push(PlanStep {
            action: action.to_string(),
            detail: format!("{} GB virtual quota (cap {} GB)", value, TARGET_GB),
        });
    }
    steps.push(PlanStep {
        action: "os-profile".to_string(),
        detail: format!("{} profile (declarative; no install executed)", spec.os.as_string()),
    });
    for p in &spec.ports {
        steps.push(PlanStep {
            action: format!("{}-port", p.mode),
            detail: format!("{} {}/{} mode={}", p.name, p.port, p.protocol, p.mode),
        });
    }
    steps.push(PlanStep {
        action: "claim-class".to_string(),
        detail: format!("{} (virtual quota; no physical capacity claimed)", spec.claim_class()),
    });
    let mut plan = SpecPlan {
        spec_name: spec.name.clone(),
        spec_hash: spec.spec_hash(),
        os: spec.os.as_string(),
        steps,
        plan_hash: String::new(),
    };
    let body = plan.body_json();
    plan.plan_hash = sha256_hex(json::stringify(&body).as_bytes());
    plan
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FleetQuota {
    pub spec_count: usize,
    pub raw: Capacity,
    pub quota: Capacity,
    pub over_target: bool,
    pub fleet_hash: String,
}

impl FleetQuota {
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("spec_count", Value::Int(self.spec_count as i64)),
            ("raw", self.raw.to_json()),
            ("quota", self.quota.to_json()),
            ("over_target", Value::Bool(self.over_target)),
            ("fleet_hash", Value::Str(self.fleet_hash.clone())),
        ])
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        out.push_str("FLEET QUOTA\n");
        out.push_str(&format!("specs: {}\n", self.spec_count));
        out.push_str(&format!(
            "raw: disk={} GB ram={} GB vram={} GB nvme={} GB\n",
            self.raw.disk_gb, self.raw.ram_gb, self.raw.vram_gb, self.raw.nvme_gb
        ));
        out.push_str(&format!(
            "quota: disk={} GB ram={} GB vram={} GB nvme={} GB\n",
            self.quota.disk_gb, self.quota.ram_gb, self.quota.vram_gb, self.quota.nvme_gb
        ));
        out.push_str(&format!("over_target: {}\n", self.over_target));
        out.push_str(&format!("fleet_hash: {}\n", self.fleet_hash));
        out
    }
}

/// Aggregate virtual quota over a fleet; each dimension is capped at TARGET_GB.
/// Order-independent: the hash uses sorted spec hashes.
pub fn fleet_quota(specs: &[VpsSpec]) -> FleetQuota {
    let mut disk: u64 = 0;
    let mut ram: u64 = 0;
    let mut vram: u64 = 0;
    let mut nvme: u64 = 0;
    let mut hashes: Vec<String> = Vec::new();
    for s in specs {
        disk = disk.saturating_add(s.capacity.disk_gb);
        ram = ram.saturating_add(s.capacity.ram_gb);
        vram = vram.saturating_add(s.capacity.vram_gb);
        nvme = nvme.saturating_add(s.capacity.nvme_gb);
        hashes.push(s.spec_hash());
    }
    let raw = Capacity::new(disk, ram, vram, nvme);
    let quota = Capacity::new(
        disk.min(TARGET_GB),
        ram.min(TARGET_GB),
        vram.min(TARGET_GB),
        nvme.min(TARGET_GB),
    );
    let over_target =
        disk > TARGET_GB || ram > TARGET_GB || vram > TARGET_GB || nvme > TARGET_GB;
    hashes.sort();
    let canonical = json::stringify(&Value::obj(vec![
        (
            "spec_hashes",
            Value::Arr(hashes.into_iter().map(Value::Str).collect()),
        ),
        ("raw", raw.to_json()),
        ("quota", quota.to_json()),
        ("over_target", Value::Bool(over_target)),
    ]));
    let fleet_hash = sha256_hex(canonical.as_bytes());
    FleetQuota {
        spec_count: specs.len(),
        raw,
        quota,
        over_target,
        fleet_hash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> VpsSpec {
        VpsSpec {
            name: "unit".to_string(),
            capacity: Capacity::new(TARGET_GB, TARGET_GB, TARGET_GB, TARGET_GB),
            os: OsProfile::Linux,
            ports: vec![PortSpec {
                name: "web".to_string(),
                mode: "ingress".to_string(),
                port: 443,
                protocol: "tcp".to_string(),
            }],
            labels: BTreeMap::new(),
        }
    }

    #[test]
    fn provision_plan_is_deterministic() {
        let s = sample();
        let a = plan_spec(&s);
        let b = plan_spec(&sample());
        assert_eq!(a, b);
        assert_eq!(a.plan_hash, b.plan_hash);
        assert_eq!(a.plan_hash.len(), 64);
        assert_eq!(a.spec_hash, s.spec_hash());
        assert_eq!(a.steps.len(), 4 + 1 + 1 + 1);
        assert_eq!(a.steps[0].action, "allocate-disk");
        assert!(a.steps[0].detail.contains("100000 GB virtual quota"));
        assert_eq!(a.steps[4].action, "os-profile");
        assert_eq!(a.steps[5].action, "ingress-port");
        assert!(a.steps[5].detail.contains("web 443/tcp"));
        assert_eq!(a.steps[6].action, "claim-class");
        let j = a.to_json();
        assert_eq!(j.get("executed").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(j.get("plan_hash").and_then(|x| x.as_str()), Some(a.plan_hash.as_str()));
        assert_eq!(j.get("reality").and_then(|x| x.as_str()), Some("SIMULATION (descriptive plan; nothing is provisioned)"));
        let steps = j.get("steps").and_then(|x| x.as_arr()).unwrap();
        assert_eq!(steps.len(), 7);
        assert!(steps.iter().all(|st| st.get("executed").and_then(|x| x.as_bool()) == Some(false)));
        let mut other = sample();
        other.capacity.ram_gb = 8;
        let c = plan_spec(&other);
        assert_ne!(a.plan_hash, c.plan_hash);
        assert!(a.render().contains("PROVISION PLAN"));
        assert!(a.render().contains("executed: false"));
        assert!(a.render().contains(&format!("plan_hash: {}", a.plan_hash)));
    }

    #[test]
    fn target_quota_and_bytes() {
        let s = sample();
        assert!(s.validate().is_empty());
        assert_eq!(s.capacity.total_gb(), 400_000);
        let bytes = s.capacity.virtual_bytes();
        assert_eq!(bytes.0, 100_000_000_000_000);
        assert_eq!(s.claim_class(), "SIMULATION");
    }

    #[test]
    fn over_target_is_rejected() {
        let mut s = sample();
        s.capacity.ram_gb = TARGET_GB + 1;
        let errs = s.validate();
        assert_eq!(errs.len(), 1);
        assert!(errs[0].contains("ram_gb"));
        assert!(errs[0].contains("hint:"));
        assert_eq!(s.capacity.quota().ram_gb, TARGET_GB);
    }

    #[test]
    fn os_profiles() {
        assert_eq!(OsProfile::from_str("linux").unwrap(), OsProfile::Linux);
        assert_eq!(OsProfile::from_str("macos").unwrap(), OsProfile::MacOs);
        assert_eq!(OsProfile::from_str("windows").unwrap(), OsProfile::Windows);
        assert_eq!(
            OsProfile::from_str("custom:haiku").unwrap(),
            OsProfile::Custom("haiku".to_string())
        );
        assert!(OsProfile::from_str("custom:").is_err());
        assert!(OsProfile::from_str("beos").is_err());
    }

    #[test]
    fn port_validation() {
        let mut s = sample();
        s.ports.push(PortSpec {
            name: "web".to_string(),
            mode: "sideways".to_string(),
            port: 80,
            protocol: "icmp".to_string(),
        });
        let errs = s.validate();
        assert!(errs.iter().any(|e| e.contains("duplicate port name")));
        assert!(errs.iter().any(|e| e.contains("invalid mode")));
        assert!(errs.iter().any(|e| e.contains("invalid protocol")));
        assert!(errs.iter().all(|e| e.contains("hint:")));
    }

    #[test]
    fn json_roundtrip_and_stable_hash() {
        let s = sample();
        let text = s.canonical_json();
        let parsed = VpsSpec::from_json(&json::parse(&text).unwrap()).unwrap();
        assert_eq!(parsed, s);
        assert_eq!(parsed.spec_hash(), s.spec_hash());
        assert_eq!(s.spec_hash().len(), 64);
    }

    #[test]
    fn diff_identical_is_empty_and_stable() {
        let s = sample();
        let d1 = diff_specs(&s, &s);
        let d2 = diff_specs(&s, &s);
        assert!(d1.is_empty());
        assert_eq!(d1.diff_hash, d2.diff_hash);
        assert_eq!(d1.from_hash, s.spec_hash());
        assert_eq!(d1.to_hash, s.spec_hash());
    }

    #[test]
    fn diff_reports_changes_in_deterministic_order() {
        let a = sample();
        let mut b = sample();
        b.capacity.ram_gb = 4;
        b.os = OsProfile::Windows;
        b.ports.push(PortSpec {
            name: "rdp".to_string(),
            mode: "ingress".to_string(),
            port: 3389,
            protocol: "tcp".to_string(),
        });
        b.labels.insert("tier".to_string(), "edge".to_string());
        let d = diff_specs(&a, &b);
        let fields: Vec<&str> = d.changes.iter().map(|c| c.field.as_str()).collect();
        assert_eq!(
            fields,
            vec!["os", "capacity.ram_gb", "port.rdp", "label.tier"]
        );
        assert_eq!(d.changes[1].before, "100000");
        assert_eq!(d.changes[1].after, "4");
        assert_eq!(d.changes[2].before, "added");
        assert_eq!(d.changes[2].after, "ingress:3389/tcp");
        assert_eq!(d.changes[3].before, "added");
        assert_eq!(d.changes[3].after, "edge");
        let d2 = diff_specs(&a, &b);
        assert_eq!(d, d2);
        assert!(d.render().contains("changes: 4"));
        assert_eq!(d.diff_hash.len(), 64);
        assert_eq!(d.to_hash, b.spec_hash());
    }

    #[test]
    fn diff_reports_removed_port() {
        let a = sample();
        let mut b = sample();
        b.ports.clear();
        let d = diff_specs(&a, &b);
        assert_eq!(d.changes.len(), 1);
        assert_eq!(d.changes[0].field, "port.web");
        assert_eq!(d.changes[0].after, "removed");
    }

    #[test]
    fn bench_specs_are_valid_and_deterministic() {
        let a = bench_specs(120);
        let b = bench_specs(120);
        assert_eq!(a.len(), 120);
        assert_eq!(a, b);
        for spec in &a {
            assert!(spec.validate().is_empty(), "invalid bench spec {}", spec.name);
        }
        let qa = fleet_quota(&a);
        let qb = fleet_quota(&b);
        assert_eq!(qa.fleet_hash, qb.fleet_hash);
        assert_eq!(qa.spec_count, 120);
        assert!(qa.over_target);
        assert_eq!(qa.quota.disk_gb, TARGET_GB);
    }

    #[test]
    fn fleet_quota_sums_and_caps() {
        let mut a = sample();
        a.capacity = Capacity::new(80, 4, 0, 40);
        a.name = "a".to_string();
        let mut b = sample();
        b.capacity = Capacity::new(160, 8, 0, 80);
        b.name = "b".to_string();
        let q = fleet_quota(&[a.clone(), b.clone()]);
        assert_eq!(q.spec_count, 2);
        assert_eq!(q.raw.disk_gb, 240);
        assert_eq!(q.raw.ram_gb, 12);
        assert_eq!(q.raw.nvme_gb, 120);
        assert_eq!(q.quota.disk_gb, 240);
        assert!(!q.over_target);
        let q_rev = fleet_quota(&[b.clone(), a.clone()]);
        assert_eq!(q.fleet_hash, q_rev.fleet_hash);

        let big1 = sample();
        let mut big2 = sample();
        big2.name = "big2".to_string();
        let over = fleet_quota(&[big1, big2]);
        assert_eq!(over.raw.ram_gb, 200_000);
        assert_eq!(over.quota.ram_gb, TARGET_GB);
        assert!(over.over_target);
        assert!(over.render().contains("over_target: true"));
    }

    #[test]
    fn validates_port_conflicts_labels_and_names() {
        let mut s = sample();
        s.ports.push(PortSpec {
            name: "web-dup".to_string(),
            mode: "ingress".to_string(),
            port: 443,
            protocol: "tcp".to_string(),
        });
        s.labels.insert("Bad Key".to_string(), "x".to_string());
        s.labels.insert("empty".to_string(), "  ".to_string());
        let errs = s.validate();
        assert!(errs.iter().any(|e| e.contains("port conflict")));
        assert!(errs.iter().any(|e| e.contains("label key")));
        assert!(errs.iter().any(|e| e.contains("empty value")));

        let mut bad_name = sample();
        bad_name.name = "Bad Name".to_string();
        bad_name.ports[0].name = "Web Port".to_string();
        let errs = bad_name.validate();
        assert!(errs.iter().any(|e| e.contains("spec name")));
        assert!(errs.iter().any(|e| e.contains("port name")));

        let mut zero = sample();
        zero.capacity = Capacity::new(0, 0, 0, 0);
        assert!(zero
            .validate()
            .iter()
            .any(|e| e.contains("at least one dimension")));
        assert!(OsProfile::from_str("custom:Bad OS").is_err());
    }

    #[test]
    fn parse_specs_single_and_fleet() {
        let single = sample();
        let parsed = parse_specs(&json::parse(&single.canonical_json()).unwrap()).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0], single);

        let fleet_json = r#"{"name":"f","specs":[
            {"name":"n1","capacity":{"disk_gb":10,"ram_gb":1,"vram_gb":0,"nvme_gb":5},"os":"linux","ports":[]},
            {"name":"n2","capacity":{"disk_gb":20,"ram_gb":2,"vram_gb":0,"nvme_gb":10},"os":"windows","ports":[]}
        ]}"#;
        let fleet = parse_specs(&json::parse(fleet_json).unwrap()).unwrap();
        assert_eq!(fleet.len(), 2);
        assert_eq!(fleet_quota(&fleet).raw.disk_gb, 30);
        assert!(parse_specs(&json::parse(r#"{"name":"f","specs":[]}"#).unwrap()).is_err());
        assert!(parse_specs(&json::parse(r#"{"name":"f","specs":{}}"#).unwrap()).is_err());

        let dup_json = r#"{"name":"f","specs":[
            {"name":"n1","capacity":{"disk_gb":10,"ram_gb":1,"vram_gb":0,"nvme_gb":5},"os":"linux","ports":[]},
            {"name":"n1","capacity":{"disk_gb":20,"ram_gb":2,"vram_gb":0,"nvme_gb":10},"os":"windows","ports":[]}
        ]}"#;
        let err = parse_specs(&json::parse(dup_json).unwrap()).unwrap_err();
        assert!(err.contains("duplicate spec name"));
        assert!(err.contains("(hint: give each spec a unique name)"));
    }
}
