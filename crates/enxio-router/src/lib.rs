//! ENXIO-ROUTER: Exodus Router inventory manifests (Vision 1).
//!
//! Only VPS nodes owned by the operator or explicitly opted in are valid.
//! Credentials are referenced as `vault:<name>` handles; no secrets here.
//! No network activity is performed by this crate.

use enxio_core::json::{self, Value};
use enxio_core::sha256::sha256_hex;
use enxio_core::spec::{Capacity, OsProfile};

pub const CONSENT_BASES: [&str; 2] = ["owner", "explicit-opt-in"];
pub const STATUSES: [&str; 3] = ["active", "idle", "retired"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consent {
    pub opt_in: bool,
    pub basis: String,
    pub recorded_at: String,
}

impl Consent {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let opt_in = v
            .get("opt_in")
            .and_then(|x| x.as_bool())
            .ok_or_else(|| "consent missing boolean opt_in".to_string())?;
        let basis = v
            .get("basis")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "consent missing basis".to_string())?
            .to_string();
        let recorded_at = v
            .get("recorded_at")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "consent missing recorded_at".to_string())?
            .to_string();
        Ok(Consent {
            opt_in,
            basis,
            recorded_at,
        })
    }

    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("opt_in", Value::Bool(self.opt_in)),
            ("basis", Value::Str(self.basis.clone())),
            ("recorded_at", Value::Str(self.recorded_at.clone())),
        ])
    }

    pub fn validate(&self, node_id: &str) -> Vec<String> {
        let mut errors = Vec::new();
        if !self.opt_in {
            errors.push(format!(
                "node {} is not opt-in: refusing to include an unauthorized host (hint: only include hosts you own or have explicit opt-in consent for)",
                node_id
            ));
        }
        if !CONSENT_BASES.contains(&self.basis.as_str()) {
            errors.push(format!(
                "node {} has invalid consent basis {:?} (expected owner or explicit-opt-in) (hint: use owner or explicit-opt-in)",
                node_id, self.basis
            ));
        }
        if self.recorded_at.trim().is_empty() {
            errors.push(format!("node {} consent missing recorded_at", node_id));
        }
        errors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth_ref: String,
    pub consent: Consent,
    pub tags: Vec<String>,
    pub capacity: Capacity,
    pub os: OsProfile,
    pub status: String,
}

impl Node {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "node missing id".to_string())?
            .to_string();
        let host = v
            .get("host")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("node {} missing host", id))?
            .to_string();
        let port_raw = v.get("port").and_then(|x| x.as_u64()).unwrap_or(22);
        if port_raw == 0 || port_raw > 65535 {
            return Err(format!("node {} port out of range: {}", id, port_raw));
        }
        let user = v
            .get("user")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("node {} missing user", id))?
            .to_string();
        let auth_ref = v
            .get("auth_ref")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("node {} missing auth_ref", id))?
            .to_string();
        let consent_v = v
            .get("consent")
            .ok_or_else(|| format!("node {} missing consent", id))?;
        let consent = Consent::from_json(consent_v)?;
        let mut tags = Vec::new();
        if let Some(arr) = v.get("tags").and_then(|x| x.as_arr()) {
            for t in arr {
                let s = t
                    .as_str()
                    .ok_or_else(|| format!("node {} tags must be strings", id))?;
                tags.push(s.to_string());
            }
        }
        let capacity = match v.get("capacity") {
            Some(c) => Capacity::from_json(c)?,
            None => Capacity::new(0, 0, 0, 0),
        };
        let os_str = v
            .get("os")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("node {} missing os", id))?;
        let os = OsProfile::from_str(os_str)?;
        let status = v
            .get("status")
            .and_then(|x| x.as_str())
            .unwrap_or("idle")
            .to_string();
        Ok(Node {
            id,
            host,
            port: port_raw as u16,
            user,
            auth_ref,
            consent,
            tags,
            capacity,
            os,
            status,
        })
    }

    pub fn to_json(&self) -> Value {
        let mut tags: Vec<String> = self.tags.clone();
        tags.sort();
        tags.dedup();
        Value::obj(vec![
            ("id", Value::Str(self.id.clone())),
            ("host", Value::Str(self.host.clone())),
            ("port", Value::Int(self.port as i64)),
            ("user", Value::Str(self.user.clone())),
            ("auth_ref", Value::Str(self.auth_ref.clone())),
            ("consent", self.consent.to_json()),
            (
                "tags",
                Value::Arr(tags.into_iter().map(Value::Str).collect()),
            ),
            ("capacity", self.capacity.to_json()),
            ("os", Value::Str(self.os.as_string())),
            ("status", Value::Str(self.status.clone())),
        ])
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if self.id.trim().is_empty() {
            errors.push("node id must not be empty".to_string());
        }
        if !self
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            errors.push(format!(
                "node id {:?} must be lowercase ascii, digits, '-' or '_' (hint: try \"sg-1\")",
                self.id
            ));
        }
        if self.host.trim().is_empty() || self.host.contains(char::is_whitespace) {
            errors.push(format!("node {} has invalid host {:?} (hint: use a bare hostname or IP without spaces)", self.id, self.host));
        }
        if self.host.contains("://") {
            errors.push(format!(
                "node {} host must be a bare hostname or IP, not a URL (hint: drop the scheme, e.g. sg1.example.com)",
                self.id
            ));
        }
        if self.port == 0 {
            errors.push(format!("node {} port must be > 0", self.id));
        }
        if self.user.trim().is_empty() {
            errors.push(format!("node {} user must not be empty", self.id));
        }
        if !self.auth_ref.starts_with("vault:") || self.auth_ref.len() <= "vault:".len() {
            errors.push(format!(
                "node {} auth_ref must be a 'vault:<name>' reference, never a secret (hint: store credentials in your vault, e.g. vault:sg-1)",
                self.id
            ));
        } else if self.auth_ref.contains(char::is_whitespace) {
            errors.push(format!("node {} auth_ref must not contain whitespace (hint: use vault:<name> without spaces)", self.id));
        }
        errors.extend(self.consent.validate(&self.id));
        if !STATUSES.contains(&self.status.as_str()) {
            errors.push(format!(
                "node {} has invalid status {:?} (expected active, idle, retired) (hint: use active, idle, or retired)",
                self.id, self.status
            ));
        }
        errors.extend(
            self.capacity
                .validate()
                .into_iter()
                .map(|e| format!("node {}: {}", self.id, e)),
        );
        errors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    pub nodes: Vec<Node>,
}

impl Inventory {
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let arr = v
            .get("nodes")
            .and_then(|x| x.as_arr())
            .ok_or_else(|| "inventory missing nodes array".to_string())?;
        let mut nodes = Vec::new();
        for item in arr {
            nodes.push(Node::from_json(item)?);
        }
        Ok(Inventory { nodes })
    }

    pub fn to_json(&self) -> Value {
        let mut nodes: Vec<&Node> = self.nodes.iter().collect();
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        Value::obj(vec![(
            "nodes",
            Value::Arr(nodes.into_iter().map(|n| n.to_json()).collect()),
        )])
    }

    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for node in &self.nodes {
            if !seen.insert(node.id.clone()) {
                errors.push(format!("duplicate node id {:?} (hint: give each node a unique id)", node.id));
            }
            errors.extend(node.validate());
        }
        errors
    }

    pub fn canonical_json(&self) -> String {
        json::stringify(&self.to_json())
    }

    pub fn attestation(&self) -> String {
        sha256_hex(self.canonical_json().as_bytes())
    }

    pub fn sorted(&self) -> Inventory {
        let mut nodes = self.nodes.clone();
        nodes.sort_by(|a, b| a.id.cmp(&b.id));
        Inventory { nodes }
    }

    pub fn merge(a: &Inventory, b: &Inventory) -> Result<Inventory, String> {
        let mut merged: std::collections::BTreeMap<String, Node> = std::collections::BTreeMap::new();
        for node in a.nodes.iter().chain(b.nodes.iter()) {
            if let Some(existing) = merged.get(&node.id) {
                if existing != node {
                    return Err(format!(
                        "merge conflict: node {:?} differs between inventories",
                        node.id
                    ));
                }
            } else {
                merged.insert(node.id.clone(), node.clone());
            }
        }
        let inv = Inventory {
            nodes: merged.into_values().collect(),
        };
        let errors = inv.validate();
        if !errors.is_empty() {
            return Err(errors.join("; "));
        }
        Ok(inv)
    }

    pub fn split_by_tag(&self, tag: &str) -> (Inventory, Inventory) {
        let mut selected = Vec::new();
        let mut rest = Vec::new();
        for node in &self.nodes {
            if node.tags.iter().any(|t| t == tag) {
                selected.push(node.clone());
            } else {
                rest.push(node.clone());
            }
        }
        (
            Inventory { nodes: selected }.sorted(),
            Inventory { nodes: rest }.sorted(),
        )
    }

    pub fn reconfigure(&self, ops: &[RouterOp]) -> Result<Inventory, String> {
        let mut nodes: Vec<Node> = self.nodes.clone();
        for op in ops {
            match op {
                RouterOp::AddNode(node) => {
                    if nodes.iter().any(|n| n.id == node.id) {
                        return Err(format!("add failed: node {:?} already exists", node.id));
                    }
                    nodes.push(node.clone());
                }
                RouterOp::RemoveNode(id) => {
                    let before = nodes.len();
                    nodes.retain(|n| &n.id != id);
                    if nodes.len() == before {
                        return Err(format!("remove failed: node {:?} not found", id));
                    }
                }
                RouterOp::Retag { id, tags } => {
                    let node = nodes
                        .iter_mut()
                        .find(|n| &n.id == id)
                        .ok_or_else(|| format!("retag failed: node {:?} not found", id))?;
                    node.tags = tags.clone();
                }
                RouterOp::SetStatus { id, status } => {
                    let node = nodes
                        .iter_mut()
                        .find(|n| &n.id == id)
                        .ok_or_else(|| format!("set_status failed: node {:?} not found", id))?;
                    node.status = status.clone();
                }
                RouterOp::SetCapacity { id, capacity } => {
                    let node = nodes
                        .iter_mut()
                        .find(|n| &n.id == id)
                        .ok_or_else(|| format!("set_capacity failed: node {:?} not found", id))?;
                    node.capacity = capacity.clone();
                }
            }
        }
        let inv = Inventory { nodes }.sorted();
        let errors = inv.validate();
        if !errors.is_empty() {
            return Err(errors.join("; "));
        }
        Ok(inv)
    }

    /// Deterministic plan diff: added/removed node ids and field-level changes.
    pub fn diff(&self, other: &Inventory) -> InventoryDiff {
        let mut a: std::collections::BTreeMap<String, &Node> = std::collections::BTreeMap::new();
        let mut b: std::collections::BTreeMap<String, &Node> = std::collections::BTreeMap::new();
        for n in &self.nodes {
            a.insert(n.id.clone(), n);
        }
        for n in &other.nodes {
            b.insert(n.id.clone(), n);
        }
        let mut added = Vec::new();
        let mut removed = Vec::new();
        let mut changed = Vec::new();
        for id in a.keys() {
            if !b.contains_key(id) {
                removed.push(id.clone());
            }
        }
        for (id, bn) in &b {
            match a.get(id) {
                None => added.push(id.clone()),
                Some(an) => changed.extend(node_field_changes(id, an, bn)),
            }
        }
        let from_attestation = self.attestation();
        let to_attestation = other.attestation();
        let body = Value::obj(vec![
            ("added", Value::Arr(added.iter().map(|id| Value::Str(id.clone())).collect())),
            ("changed", Value::Arr(changed.iter().map(|c| c.to_json()).collect())),
            ("from_attestation", Value::Str(from_attestation.clone())),
            ("removed", Value::Arr(removed.iter().map(|id| Value::Str(id.clone())).collect())),
            ("to_attestation", Value::Str(to_attestation.clone())),
        ]);
        let diff_hash = sha256_hex(json::stringify(&body).as_bytes());
        InventoryDiff {
            from_attestation,
            to_attestation,
            added,
            removed,
            changed,
            diff_hash,
        }
    }

    /// Build reconfigure ops that transform `to` back into `from`.
    /// Nodes whose non-op fields (host/port/user/auth_ref/consent/os) differ are
    /// replaced (remove + add); tag/status/capacity changes use targeted ops.
    pub fn rollback_ops(from: &Inventory, to: &Inventory) -> Vec<RouterOp> {
        let mut a: std::collections::BTreeMap<String, &Node> = std::collections::BTreeMap::new();
        let mut b: std::collections::BTreeMap<String, &Node> = std::collections::BTreeMap::new();
        for n in &from.nodes {
            a.insert(n.id.clone(), n);
        }
        for n in &to.nodes {
            b.insert(n.id.clone(), n);
        }
        let mut ops = Vec::new();
        let mut ids: Vec<String> = a.keys().chain(b.keys()).cloned().collect();
        ids.sort();
        ids.dedup();
        for id in ids {
            match (a.get(&id), b.get(&id)) {
                (Some(an), Some(bn)) => {
                    let structural = an.host != bn.host
                        || an.port != bn.port
                        || an.user != bn.user
                        || an.auth_ref != bn.auth_ref
                        || an.consent != bn.consent
                        || an.os != bn.os;
                    if structural {
                        ops.push(RouterOp::RemoveNode(id.clone()));
                        ops.push(RouterOp::AddNode((*an).clone()));
                    } else {
                        if node_tags_string(an) != node_tags_string(bn) {
                            ops.push(RouterOp::Retag {
                                id: id.clone(),
                                tags: an.tags.clone(),
                            });
                        }
                        if an.status != bn.status {
                            ops.push(RouterOp::SetStatus {
                                id: id.clone(),
                                status: an.status.clone(),
                            });
                        }
                        if an.capacity != bn.capacity {
                            ops.push(RouterOp::SetCapacity {
                                id: id.clone(),
                                capacity: an.capacity.clone(),
                            });
                        }
                    }
                }
                (Some(an), None) => ops.push(RouterOp::AddNode((*an).clone())),
                (None, Some(_)) => ops.push(RouterOp::RemoveNode(id.clone())),
                (None, None) => {}
            }
        }
        ops
    }

    /// Deterministic health report derived from manifest status only.
    pub fn health_report(&self) -> Vec<NodeHealth> {
        let mut out = Vec::new();
        for node in self.sorted().nodes {
            let score = match node.status.as_str() {
                "active" => 100,
                "idle" => 80,
                _ => 0,
            };
            out.push(NodeHealth {
                node_id: node.id,
                status: node.status,
                health_score: score,
                reality: "SIMULATION".to_string(),
            });
        }
        out
    }

    /// Descriptive connection plan; nothing is executed in v0.1.0.
    pub fn connection_plan(&self) -> Vec<ConnectionStep> {
        let mut out = Vec::new();
        for node in self.sorted().nodes {
            if node.status == "retired" {
                continue;
            }
            out.push(ConnectionStep {
                node_id: node.id,
                protocol: "ssh".to_string(),
                host: node.host,
                port: node.port,
                user: node.user,
                auth_ref: node.auth_ref,
                executed: false,
            });
        }
        out
    }

    /// Canonical descriptive plan body: connection steps + health report, all
    /// `executed=false` and labelled SIMULATION.
    pub fn plan_body(&self) -> Value {
        let steps: Vec<Value> = self
            .connection_plan()
            .iter()
            .map(|s| {
                Value::obj(vec![
                    ("action", Value::Str("connect".to_string())),
                    ("auth_ref", Value::Str(s.auth_ref.clone())),
                    ("executed", Value::Bool(false)),
                    ("host", Value::Str(s.host.clone())),
                    ("node_id", Value::Str(s.node_id.clone())),
                    ("port", Value::Int(s.port as i64)),
                    ("protocol", Value::Str(s.protocol.clone())),
                    ("user", Value::Str(s.user.clone())),
                ])
            })
            .collect();
        let health: Vec<Value> = self
            .health_report()
            .iter()
            .map(|h| {
                Value::obj(vec![
                    ("health_score", Value::Int(h.health_score as i64)),
                    ("node_id", Value::Str(h.node_id.clone())),
                    ("reality", Value::Str(h.reality.clone())),
                    ("status", Value::Str(h.status.clone())),
                ])
            })
            .collect();
        Value::obj(vec![
            ("attestation", Value::Str(self.attestation())),
            ("claim_class", Value::Str("SIMULATION".to_string())),
            ("executed", Value::Bool(false)),
            ("health", Value::Arr(health)),
            ("reality", Value::Str("SIMULATION (descriptive plan; nothing is executed)".to_string())),
            ("steps", Value::Arr(steps)),
        ])
    }

    /// SHA-256 of the canonical plan body.
    pub fn plan_hash(&self) -> String {
        sha256_hex(json::stringify(&self.plan_body()).as_bytes())
    }

    /// Plan body plus `plan_hash`, for `router plan --json`.
    pub fn plan_json(&self) -> Value {
        let mut pairs = match self.plan_body() {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("plan_hash".to_string(), Value::Str(self.plan_hash())));
        Value::Obj(pairs.into_iter().collect())
    }

    /// Run every node through a connector simulation in sorted node order.
    pub fn simulate_with<C: Connector>(&self, connector: &C) -> Vec<ConnectorReport> {
        self.sorted()
            .nodes
            .iter()
            .map(|node| connector.simulate(node))
            .collect()
    }

    /// Run every node through the built-in mock loopback connector (no network).
    pub fn simulate(&self) -> Vec<ConnectorReport> {
        self.simulate_with(&MockLoopbackConnector)
    }

    pub fn simulation_body(&self) -> Value {
        let reports = self.simulate();
        let connects = reports
            .iter()
            .filter(|r| r.outcome == "would-connect")
            .count();
        let items: Vec<Value> = reports
            .iter()
            .map(|r| {
                Value::obj(vec![
                    ("connector", Value::Str(r.connector.clone())),
                    ("detail", Value::Str(r.detail.clone())),
                    ("executed", Value::Bool(false)),
                    ("node_id", Value::Str(r.node_id.clone())),
                    ("outcome", Value::Str(r.outcome.clone())),
                    ("reality", Value::Str(r.reality.clone())),
                ])
            })
            .collect();
        Value::obj(vec![
            ("attestation", Value::Str(self.attestation())),
            ("claim_class", Value::Str("SIMULATION".to_string())),
            ("connector", Value::Str("mock-loopback".to_string())),
            ("executed", Value::Bool(false)),
            ("reality", Value::Str("SIMULATION (mock connector; no network activity)".to_string())),
            ("reports", Value::Arr(items)),
            ("simulated_connects", Value::Int(connects as i64)),
        ])
    }

    pub fn simulation_hash(&self) -> String {
        sha256_hex(json::stringify(&self.simulation_body()).as_bytes())
    }

    pub fn simulation_json(&self) -> Value {
        let mut pairs = match self.simulation_body() {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("simulation_hash".to_string(), Value::Str(self.simulation_hash())));
        Value::Obj(pairs.into_iter().collect())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorReport {
    pub node_id: String,
    pub connector: String,
    pub outcome: String,
    pub detail: String,
    pub executed: bool,
    pub reality: String,
}

/// Connector interface. Real network connectors are intentionally not implemented;
/// this trait exists so simulations can be tested deterministically offline.
pub trait Connector {
    fn name(&self) -> &'static str;
    fn simulate(&self, node: &Node) -> ConnectorReport;
}

/// Deterministic offline mock connector: reports what *would* happen, never connects.
pub struct MockLoopbackConnector;

impl Connector for MockLoopbackConnector {
    fn name(&self) -> &'static str {
        "mock-loopback"
    }

    fn simulate(&self, node: &Node) -> ConnectorReport {
        let (outcome, detail) = if node.status == "retired" {
            (
                "skipped-retired",
                format!("node={} status=retired (skipped)", node.id),
            )
        } else if !node.consent.opt_in {
            (
                "skipped-no-consent",
                format!("node={} opt_in=false (skipped; consent required)", node.id),
            )
        } else if !node.auth_ref.starts_with("vault:") {
            (
                "blocked-no-vault-ref",
                format!("node={} auth_ref is not a vault: handle (blocked)", node.id),
            )
        } else {
            (
                "would-connect",
                format!(
                    "node={} host={} port={} user={} auth_ref={} (no network activity)",
                    node.id, node.host, node.port, node.user, node.auth_ref
                ),
            )
        };
        ConnectorReport {
            node_id: node.id.clone(),
            connector: self.name().to_string(),
            outcome: outcome.to_string(),
            detail,
            executed: false,
            reality: "SIMULATION".to_string(),
        }
    }
}

/// Deterministic synthetic inventory for large-fleet benchmarks (Q19).
/// Produces `count` opt-in nodes with `vault:` refs and varied capacity/status.
pub fn bench_inventory(count: usize) -> Inventory {
    let os_cycle = ["linux", "windows", "macos"];
    let mut nodes = Vec::with_capacity(count);
    for i in 0..count {
        let iu = i as u64;
        let capacity = Capacity::new(
            10 + (iu * 37) % 900,
            2 + (iu * 7) % 62,
            (iu * 3) % 48,
            5 + (iu * 11) % 400,
        );
        let status = match i % 5 {
            0 => "retired",
            1 | 3 => "active",
            _ => "idle",
        };
        let id = format!("bench-node-{:03}", i);
        let v = Value::obj(vec![
            ("id", Value::Str(id.clone())),
            ("host", Value::Str(format!("{}.bench.example.com", id))),
            ("port", Value::Int(22)),
            ("user", Value::Str("ops".to_string())),
            ("auth_ref", Value::Str(format!("vault:{}", id))),
            (
                "consent",
                Value::obj(vec![
                    ("opt_in", Value::Bool(true)),
                    ("basis", Value::Str("explicit-opt-in".to_string())),
                    ("recorded_at", Value::Str("2027-01-01T00:00:00Z".to_string())),
                ]),
            ),
            (
                "tags",
                Value::Arr(vec![
                    Value::Str("bench".to_string()),
                    Value::Str("pool-a".to_string()),
                ]),
            ),
            ("capacity", capacity.to_json()),
            (
                "os",
                Value::Str(os_cycle[i % os_cycle.len()].to_string()),
            ),
            ("status", Value::Str(status.to_string())),
        ]);
        if let Ok(node) = Node::from_json(&v) {
            nodes.push(node);
        }
    }
    Inventory { nodes }
}

/// Offline attestation/challenge record for an inventory (Sprint 2).
/// Proves manifest integrity and opt-in counts; performs no network probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeChange {
    pub id: String,
    pub field: String,
    pub before: String,
    pub after: String,
}

impl NodeChange {
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("id", Value::Str(self.id.clone())),
            ("field", Value::Str(self.field.clone())),
            ("before", Value::Str(self.before.clone())),
            ("after", Value::Str(self.after.clone())),
        ])
    }
}

/// Deterministic plan diff between two inventories (Sprint 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryDiff {
    pub from_attestation: String,
    pub to_attestation: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<NodeChange>,
    pub diff_hash: String,
}

impl InventoryDiff {
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("added", Value::Arr(self.added.iter().map(|id| Value::Str(id.clone())).collect())),
            (
                "changed",
                Value::Arr(self.changed.iter().map(|c| c.to_json()).collect()),
            ),
            ("diff_hash", Value::Str(self.diff_hash.clone())),
            ("from_attestation", Value::Str(self.from_attestation.clone())),
            ("removed", Value::Arr(self.removed.iter().map(|id| Value::Str(id.clone())).collect())),
            ("to_attestation", Value::Str(self.to_attestation.clone())),
        ])
    }
}

fn node_tags_string(node: &Node) -> String {
    let mut tags = node.tags.clone();
    tags.sort();
    tags.dedup();
    tags.join(",")
}

fn node_field_changes(id: &str, a: &Node, b: &Node) -> Vec<NodeChange> {
    let mut out = Vec::new();
    let mut push = |field: &str, before: String, after: String| {
        if before != after {
            out.push(NodeChange {
                id: id.to_string(),
                field: field.to_string(),
                before,
                after,
            });
        }
    };
    push("host", a.host.clone(), b.host.clone());
    push("port", a.port.to_string(), b.port.to_string());
    push("user", a.user.clone(), b.user.clone());
    push("auth_ref", a.auth_ref.clone(), b.auth_ref.clone());
    push(
        "consent",
        json::stringify(&a.consent.to_json()),
        json::stringify(&b.consent.to_json()),
    );
    push("tags", node_tags_string(a), node_tags_string(b));
    push(
        "capacity",
        json::stringify(&a.capacity.to_json()),
        json::stringify(&b.capacity.to_json()),
    );
    push("os", a.os.as_string(), b.os.as_string());
    push("status", a.status.clone(), b.status.clone());
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttestationRecord {
    pub attestation: String,
    pub challenge: String,
    pub response: String,
    pub node_count: usize,
    pub opt_in_nodes: usize,
    pub reality: String,
}

impl AttestationRecord {
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("attestation", Value::Str(self.attestation.clone())),
            ("challenge", Value::Str(self.challenge.clone())),
            ("node_count", Value::Int(self.node_count as i64)),
            ("opt_in_nodes", Value::Int(self.opt_in_nodes as i64)),
            ("reality", Value::Str(self.reality.clone())),
            ("response", Value::Str(self.response.clone())),
        ])
    }

    pub fn from_json(v: &Value) -> Result<Self, String> {
        let field = |name: &str| -> Result<String, String> {
            v.get(name)
                .and_then(|x| x.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("attestation record missing string {}", name))
        };
        let count = |name: &str| -> Result<usize, String> {
            v.get(name)
                .and_then(|x| x.as_u64())
                .map(|n| n as usize)
                .ok_or_else(|| format!("attestation record missing integer {}", name))
        };
        Ok(AttestationRecord {
            attestation: field("attestation")?,
            challenge: field("challenge")?,
            response: field("response")?,
            node_count: count("node_count")?,
            opt_in_nodes: count("opt_in_nodes")?,
            reality: field("reality")?,
        })
    }
}

/// Build a deterministic attestation record for an inventory.
/// Without a nonce the challenge is derived from the attestation hash, so the
/// record is reproducible from the manifest alone.
pub fn attest_inventory(inv: &Inventory, nonce: Option<&str>) -> AttestationRecord {
    let attestation = inv.attestation();
    let challenge = match nonce {
        Some(n) if !n.trim().is_empty() => n.trim().to_string(),
        _ => sha256_hex(format!("enxio-challenge:{}", attestation).as_bytes()),
    };
    let response = sha256_hex(format!("enxio-response:{}:{}", attestation, challenge).as_bytes());
    AttestationRecord {
        attestation,
        challenge,
        response,
        node_count: inv.nodes.len(),
        opt_in_nodes: inv.nodes.iter().filter(|n| n.consent.opt_in).count(),
        reality: "SIMULATION".to_string(),
    }
}

/// Check a recorded attestation against the current manifest.
pub fn verify_attestation(inv: &Inventory, rec: &AttestationRecord) -> Result<(), String> {
    let expected = attest_inventory(inv, Some(&rec.challenge));
    if rec.attestation != expected.attestation {
        return Err(format!(
            "attestation mismatch: record {} vs manifest {} (hint: the inventory changed since attestation; re-run `enxio router attest`)",
            rec.attestation, expected.attestation
        ));
    }
    if rec.response != expected.response {
        return Err(format!(
            "challenge response mismatch for challenge {} (hint: the record was edited or produced for another manifest)",
            rec.challenge
        ));
    }
    if rec.node_count != expected.node_count || rec.opt_in_nodes != expected.opt_in_nodes {
        return Err(format!(
            "node count mismatch: record {}/{} vs manifest {}/{} (hint: re-run `enxio router attest`)",
            rec.opt_in_nodes, rec.node_count, expected.opt_in_nodes, expected.node_count
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeHealth {
    pub node_id: String,
    pub status: String,
    pub health_score: u32,
    pub reality: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionStep {
    pub node_id: String,
    pub protocol: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth_ref: String,
    pub executed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterOp {
    AddNode(Node),
    RemoveNode(String),
    Retag { id: String, tags: Vec<String> },
    SetStatus { id: String, status: String },
    SetCapacity { id: String, capacity: Capacity },
}

impl RouterOp {
    pub fn to_json(&self) -> Value {
        match self {
            RouterOp::AddNode(node) => Value::obj(vec![
                ("op", Value::Str("add".to_string())),
                ("node", node.to_json()),
            ]),
            RouterOp::RemoveNode(id) => Value::obj(vec![
                ("op", Value::Str("remove".to_string())),
                ("id", Value::Str(id.clone())),
            ]),
            RouterOp::Retag { id, tags } => Value::obj(vec![
                ("op", Value::Str("retag".to_string())),
                ("id", Value::Str(id.clone())),
                (
                    "tags",
                    Value::Arr(tags.iter().map(|t| Value::Str(t.clone())).collect()),
                ),
            ]),
            RouterOp::SetStatus { id, status } => Value::obj(vec![
                ("op", Value::Str("set_status".to_string())),
                ("id", Value::Str(id.clone())),
                ("status", Value::Str(status.clone())),
            ]),
            RouterOp::SetCapacity { id, capacity } => Value::obj(vec![
                ("op", Value::Str("set_capacity".to_string())),
                ("id", Value::Str(id.clone())),
                ("capacity", capacity.to_json()),
            ]),
        }
    }

    pub fn from_json(v: &Value) -> Result<Self, String> {
        let op = v
            .get("op")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "reconfigure op missing 'op'".to_string())?;
        match op {
            "add" => {
                let node_v = v
                    .get("node")
                    .ok_or_else(|| "op add missing node".to_string())?;
                Ok(RouterOp::AddNode(Node::from_json(node_v)?))
            }
            "remove" => {
                let id = v
                    .get("id")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| "op remove missing id".to_string())?
                    .to_string();
                Ok(RouterOp::RemoveNode(id))
            }
            "retag" => {
                let id = v
                    .get("id")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| "op retag missing id".to_string())?
                    .to_string();
                let mut tags = Vec::new();
                if let Some(arr) = v.get("tags").and_then(|x| x.as_arr()) {
                    for t in arr {
                        tags.push(
                            t.as_str()
                                .ok_or_else(|| "op retag tags must be strings".to_string())?
                                .to_string(),
                        );
                    }
                } else {
                    return Err("op retag missing tags array".to_string());
                }
                Ok(RouterOp::Retag { id, tags })
            }
            "set_status" => {
                let id = v
                    .get("id")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| "op set_status missing id".to_string())?
                    .to_string();
                let status = v
                    .get("status")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| "op set_status missing status".to_string())?
                    .to_string();
                Ok(RouterOp::SetStatus { id, status })
            }
            "set_capacity" => {
                let id = v
                    .get("id")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| "op set_capacity missing id".to_string())?
                    .to_string();
                let cap_v = v
                    .get("capacity")
                    .ok_or_else(|| "op set_capacity missing capacity".to_string())?;
                let capacity = Capacity::from_json(cap_v)?;
                Ok(RouterOp::SetCapacity { id, capacity })
            }
            other => Err(format!("unknown reconfigure op {:?}", other)),
        }
    }

    pub fn parse_ops(v: &Value) -> Result<Vec<RouterOp>, String> {
        let arr = v
            .get("ops")
            .and_then(|x| x.as_arr())
            .ok_or_else(|| "ops manifest missing ops array".to_string())?;
        let mut ops = Vec::new();
        for item in arr {
            ops.push(RouterOp::from_json(item)?);
        }
        Ok(ops)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_and_rollback_roundtrip() {
        let base = Inventory::from_json(&json::parse(include_str!("../../../examples/router-inventory.json")).unwrap()).unwrap();
        let ops_v = json::parse(include_str!("../../../examples/reconfigure-ops.json")).unwrap();
        let ops = RouterOp::parse_ops(&ops_v).unwrap();
        let changed = base.reconfigure(&ops).unwrap();
        let diff = base.diff(&changed);
        assert!(diff.added.is_empty());
        assert!(diff.removed.is_empty());
        assert!(diff.changed.iter().any(|c| c.id == "sg-1" && c.field == "tags"));
        assert!(diff.changed.iter().any(|c| c.id == "sg-1" && c.field == "status" && c.before == "idle" && c.after == "active"));
        assert!(diff.changed.iter().any(|c| c.id == "eu-1" && c.field == "capacity"));
        assert_eq!(diff.diff_hash.len(), 64);
        assert_eq!(diff.diff_hash, base.diff(&changed).diff_hash);
        let rb = Inventory::rollback_ops(&base, &changed);
        assert!(!rb.is_empty());
        let restored = changed.reconfigure(&rb).unwrap();
        assert_eq!(restored.attestation(), base.attestation());
        let mut with_new = base.clone();
        let mut extra = base.nodes[0].clone();
        extra.id = "us-1".to_string();
        extra.host = "us1.example.com".to_string();
        extra.auth_ref = "vault:us-1".to_string();
        extra.host = "us1.example.com".to_string();
        with_new.nodes.push(extra);
        with_new.nodes.retain(|n| n.id != "eu-1");
        let d2 = base.diff(&with_new);
        assert_eq!(d2.added, vec!["us-1".to_string()]);
        assert_eq!(d2.removed, vec!["eu-1".to_string()]);
        let rb2 = Inventory::rollback_ops(&base, &with_new);
        let restored2 = with_new.reconfigure(&rb2).unwrap();
        assert_eq!(restored2.attestation(), base.attestation());
        let mut changed_host = base.clone();
        changed_host.nodes[0].host = "sg1-new.example.com".to_string();
        let rb3 = Inventory::rollback_ops(&base, &changed_host);
        let restored3 = changed_host.reconfigure(&rb3).unwrap();
        assert_eq!(restored3.attestation(), base.attestation());
    }

    #[test]
    fn mock_connector_simulation_is_deterministic() {
        let inv = Inventory::from_json(&json::parse(include_str!("../../../examples/router-inventory.json")).unwrap()).unwrap();
        let a = inv.simulation_json();
        let b = inv.simulation_json();
        assert_eq!(a, b);
        let hash = inv.simulation_hash();
        assert_eq!(hash.len(), 64);
        assert_eq!(a.get("simulation_hash").and_then(|x| x.as_str()), Some(hash.as_str()));
        assert_eq!(a.get("connector").and_then(|x| x.as_str()), Some("mock-loopback"));
        assert_eq!(a.get("executed").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(a.get("claim_class").and_then(|x| x.as_str()), Some("SIMULATION"));
        assert_eq!(a.get("simulated_connects").and_then(|x| x.as_i64()), Some(2));
        let reports = a.get("reports").and_then(|x| x.as_arr()).unwrap();
        assert_eq!(reports.len(), 2);
        assert!(reports.iter().all(|r| r.get("outcome").and_then(|x| x.as_str()) == Some("would-connect")));
        assert!(reports.iter().all(|r| r.get("executed").and_then(|x| x.as_bool()) == Some(false)));
        assert!(reports.iter().all(|r| r.get("reality").and_then(|x| x.as_str()) == Some("SIMULATION")));
        assert!(reports.iter().all(|r| !r.get("detail").and_then(|x| x.as_str()).unwrap().contains("password")));
        let mut changed = inv.clone();
        changed.nodes[0].host = "changed.example.com".to_string();
        assert_ne!(hash, changed.simulation_hash());
        let mut retired = inv.clone();
        retired.nodes[0].status = "retired".to_string();
        let sim = retired.simulate();
        assert!(sim.iter().any(|r| r.outcome == "skipped-retired"));
        assert_eq!(retired.simulation_json().get("simulated_connects").and_then(|x| x.as_i64()), Some(1));
        let mut no_consent = inv.clone();
        no_consent.nodes[0].consent.opt_in = false;
        assert!(no_consent.simulate().iter().any(|r| r.outcome == "skipped-no-consent"));
        let mut no_vault = inv.clone();
        no_vault.nodes[0].auth_ref = "inline-secret".to_string();
        let blocked = no_vault.simulate();
        assert!(blocked.iter().any(|r| r.outcome == "blocked-no-vault-ref"));
        assert!(blocked.iter().all(|r| !r.detail.contains("inline-secret")));
    }

    #[test]
    fn plan_json_is_deterministic() {
        let inv = Inventory::from_json(&json::parse(include_str!("../../../examples/router-inventory.json")).unwrap()).unwrap();
        let a = inv.plan_json();
        let b = inv.plan_json();
        assert_eq!(a, b);
        let hash = inv.plan_hash();
        assert_eq!(hash.len(), 64);
        assert_eq!(a.get("plan_hash").and_then(|x| x.as_str()), Some(hash.as_str()));
        assert_eq!(a.get("executed").and_then(|x| x.as_bool()), Some(false));
        assert_eq!(a.get("claim_class").and_then(|x| x.as_str()), Some("SIMULATION"));
        assert_eq!(a.get("attestation").and_then(|x| x.as_str()), Some(inv.attestation().as_str()));
        let steps = a.get("steps").and_then(|x| x.as_arr()).unwrap();
        assert_eq!(steps.len(), inv.connection_plan().len());
        assert!(steps.iter().all(|st| st.get("executed").and_then(|x| x.as_bool()) == Some(false)));
        assert!(steps.iter().all(|st| st.get("auth_ref").and_then(|x| x.as_str()).map(|r| r.starts_with("vault:")).unwrap_or(false)));
        let health = a.get("health").and_then(|x| x.as_arr()).unwrap();
        assert_eq!(health.len(), inv.nodes.len());
        let mut changed = inv.clone();
        changed.nodes[0].host = "changed.example.com".to_string();
        assert_ne!(hash, changed.plan_hash());
    }

    #[test]
    fn attestation_roundtrip_and_tamper_detection() {
        let inv = Inventory::from_json(&json::parse(include_str!("../../../examples/router-inventory.json")).unwrap()).unwrap();
        let rec = attest_inventory(&inv, None);
        assert_eq!(rec.attestation, inv.attestation());
        assert_eq!(rec.node_count, 2);
        assert_eq!(rec.opt_in_nodes, 2);
        assert_eq!(rec.reality, "SIMULATION");
        let again = attest_inventory(&inv, None);
        assert_eq!(rec, again);
        let parsed = AttestationRecord::from_json(&json::parse(&json::stringify(&rec.to_json())).unwrap()).unwrap();
        assert_eq!(parsed, rec);
        assert!(verify_attestation(&inv, &parsed).is_ok());
        let custom = attest_inventory(&inv, Some("nonce-123"));
        assert_eq!(custom.challenge, "nonce-123");
        assert_ne!(custom.response, rec.response);
        assert!(verify_attestation(&inv, &custom).is_ok());
        let mut bad = rec.clone();
        bad.response = "0".repeat(64);
        assert!(verify_attestation(&inv, &bad).is_err());
        let mut changed = inv.clone();
        changed.nodes[0].status = "active".to_string();
        assert!(verify_attestation(&changed, &rec).is_err());
    }

    #[test]
    fn bench_inventory_is_valid_and_deterministic() {
        let a = bench_inventory(120);
        let b = bench_inventory(120);
        assert_eq!(a.nodes.len(), 120);
        assert_eq!(a.attestation(), b.attestation());
        assert!(a.validate().is_empty(), "errors: {:?}", a.validate());
        assert_eq!(a.connection_plan().len(), 96);
        assert_eq!(a.health_report().len(), 120);
    }
    use enxio_core::json::parse;

    fn node(id: &str, host: &str, tags: &[&str], status: &str) -> Node {
        Node {
            id: id.to_string(),
            host: host.to_string(),
            port: 22,
            user: "ops".to_string(),
            auth_ref: format!("vault:{}", id),
            consent: Consent {
                opt_in: true,
                basis: "owner".to_string(),
                recorded_at: "2027-01-01T00:00:00Z".to_string(),
            },
            tags: tags.iter().map(|s| s.to_string()).collect(),
            capacity: Capacity::new(80, 4, 0, 40),
            os: OsProfile::Linux,
            status: status.to_string(),
        }
    }

    fn inv(nodes: Vec<Node>) -> Inventory {
        Inventory { nodes }
    }

    #[test]
    fn consent_is_mandatory() {
        let mut n = node("sg-1", "sg1.example.com", &["asia"], "idle");
        n.consent.opt_in = false;
        let errors = inv(vec![n]).validate();
        assert!(errors.iter().any(|e| e.contains("not opt-in")));
        let mut n2 = node("sg-2", "sg2.example.com", &["asia"], "idle");
        n2.consent.basis = "scraped".to_string();
        let errors = inv(vec![n2]).validate();
        assert!(errors.iter().any(|e| e.contains("invalid consent basis")));
    }

    #[test]
    fn secrets_are_rejected_in_auth_ref() {
        let mut n = node("us-1", "us1.example.com", &["us"], "active");
        n.auth_ref = "ssh-rsa AAAA...".to_string();
        let errors = inv(vec![n]).validate();
        assert!(errors.iter().any(|e| e.contains("vault:<name>")));
    }

    #[test]
    fn merge_split_reconfigure() {
        let a = inv(vec![node("sg-1", "sg1.example.com", &["asia"], "idle")]);
        let b = inv(vec![
            node("sg-1", "sg1.example.com", &["asia"], "idle"),
            node("eu-1", "eu1.example.com", &["europe"], "active"),
        ]);
        let merged = Inventory::merge(&a, &b).unwrap();
        assert_eq!(merged.nodes.len(), 2);
        let (asia, rest) = merged.split_by_tag("asia");
        assert_eq!(asia.nodes.len(), 1);
        assert_eq!(rest.nodes.len(), 1);
        let ops = vec![
            RouterOp::Retag {
                id: "sg-1".to_string(),
                tags: vec!["asia".to_string(), "pool-a".to_string()],
            },
            RouterOp::SetStatus {
                id: "sg-1".to_string(),
                status: "active".to_string(),
            },
        ];
        let changed = merged.reconfigure(&ops).unwrap();
        let sg = changed.nodes.iter().find(|n| n.id == "sg-1").unwrap();
        assert_eq!(sg.status, "active");
        assert!(sg.tags.contains(&"pool-a".to_string()));
        assert_ne!(changed.attestation(), merged.attestation());
    }

    #[test]
    fn merge_conflict_detected() {
        let a = inv(vec![node("sg-1", "sg1.example.com", &["asia"], "idle")]);
        let b = inv(vec![node("sg-1", "sg1-other.example.com", &["asia"], "idle")]);
        assert!(Inventory::merge(&a, &b).is_err());
    }

    #[test]
    fn reconfigure_rejects_unauthorized_add() {
        let base = inv(vec![node("sg-1", "sg1.example.com", &["asia"], "idle")]);
        let mut bad = node("evil", "evil.example.com", &[], "idle");
        bad.consent.opt_in = false;
        let res = base.reconfigure(&[RouterOp::AddNode(bad)]);
        assert!(res.is_err());
    }

    #[test]
    fn plan_is_descriptive_only() {
        let base = inv(vec![
            node("sg-1", "sg1.example.com", &["asia"], "idle"),
            node("old-1", "old.example.com", &["asia"], "retired"),
        ]);
        let plan = base.connection_plan();
        assert_eq!(plan.len(), 1);
        assert!(!plan[0].executed);
        assert_eq!(plan[0].auth_ref, "vault:sg-1");
        let health = base.health_report();
        assert_eq!(health.len(), 2);
        assert!(health.iter().all(|h| h.reality == "SIMULATION"));
    }

    #[test]
    fn json_roundtrip_and_stable_attestation() {
        let base = inv(vec![
            node("sg-1", "sg1.example.com", &["asia"], "idle"),
            node("eu-1", "eu1.example.com", &["europe"], "active"),
        ]);
        let text = base.canonical_json();
        let parsed = Inventory::from_json(&parse(&text).unwrap()).unwrap();
        assert_eq!(parsed.attestation(), base.attestation());
        assert_eq!(parsed.canonical_json(), text);
        let ops = vec![RouterOp::SetCapacity {
            id: "sg-1".to_string(),
            capacity: Capacity::new(160, 8, 0, 80),
        }];
        let changed = base.reconfigure(&ops).unwrap();
        let sg = changed.nodes.iter().find(|n| n.id == "sg-1").unwrap();
        assert_eq!(sg.capacity.disk_gb, 160);
    }
}
