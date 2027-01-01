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
                    "{}={} GB exceeds the {} TB vision target cap ({} GB)",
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
                Err("custom OS profile requires a name after 'custom:'".to_string())
            } else {
                Ok(OsProfile::Custom(name.to_string()))
            }
        } else {
            Err(format!(
                "unknown OS profile {:?} (expected linux, macos, windows, or custom:<name>)",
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
            .ok_or_else(|| "port missing name".to_string())?
            .to_string();
        let mode = v
            .get("mode")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("port {} missing mode", name))?
            .to_string();
        let port_raw = v
            .get("port")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| format!("port {} missing integer port", name))?;
        if port_raw == 0 || port_raw > 65535 {
            return Err(format!("port {} out of range 1..=65535: {}", name, port_raw));
        }
        let protocol = v
            .get("protocol")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("port {} missing protocol", name))?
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
            errors.push("port name must not be empty".to_string());
        }
        if self.mode != "ingress" && self.mode != "egress" {
            errors.push(format!(
                "port {} has invalid mode {:?} (expected ingress or egress)",
                self.name, self.mode
            ));
        }
        if self.protocol != "tcp" && self.protocol != "udp" {
            errors.push(format!(
                "port {} has invalid protocol {:?} (expected tcp or udp)",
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
            .ok_or_else(|| "spec missing name".to_string())?
            .to_string();
        let capacity_v = v
            .get("capacity")
            .ok_or_else(|| "spec missing capacity".to_string())?;
        let capacity = Capacity::from_json(capacity_v)?;
        let os_str = v
            .get("os")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "spec missing os".to_string())?;
        let os = OsProfile::from_str(os_str)?;
        let mut ports = Vec::new();
        if let Some(arr) = v.get("ports").and_then(|x| x.as_arr()) {
            for item in arr {
                ports.push(PortSpec::from_json(item)?);
            }
        } else if v.get("ports").is_some() {
            return Err("spec ports must be an array".to_string());
        }
        let mut labels = BTreeMap::new();
        if let Some(map) = v.get("labels").and_then(|x| x.as_obj()) {
            for (k, val) in map {
                let s = val
                    .as_str()
                    .ok_or_else(|| format!("label {} must be a string", k))?;
                labels.insert(k.clone(), s.to_string());
            }
        } else if v.get("labels").is_some() && !v.get("labels").unwrap().is_null() {
            return Err("spec labels must be an object".to_string());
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
        }
        errors.extend(self.capacity.validate());
        let mut seen = BTreeMap::new();
        for p in &self.ports {
            errors.extend(p.validate());
            if let Some(prev) = seen.insert(p.name.clone(), p.mode.clone()) {
                errors.push(format!(
                    "duplicate port name {:?} ({} vs {})",
                    p.name, prev, p.mode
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
}
