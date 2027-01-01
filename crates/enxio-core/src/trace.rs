//! Hash-chained proof trace (CSTLR-CPM).

use crate::json::{self, Value};
use crate::sha256::sha256_hex;
use crate::GENESIS_SEED;

pub fn genesis_hash() -> String {
    sha256_hex(GENESIS_SEED.as_bytes())
}

pub fn record_hash(seq: u64, kind: &str, payload: &str, prev: &str) -> String {
    let canonical = json::stringify(&Value::Arr(vec![
        Value::Int(seq as i64),
        Value::Str(kind.to_string()),
        Value::Str(payload.to_string()),
        Value::Str(prev.to_string()),
    ]));
    sha256_hex(canonical.as_bytes())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceRecord {
    pub seq: u64,
    pub kind: String,
    pub payload: String,
    pub prev: String,
    pub hash: String,
}

impl TraceRecord {
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("seq", Value::Int(self.seq as i64)),
            ("kind", Value::Str(self.kind.clone())),
            ("payload", Value::Str(self.payload.clone())),
            ("prev", Value::Str(self.prev.clone())),
            ("hash", Value::Str(self.hash.clone())),
        ])
    }

    pub fn from_json(v: &Value) -> Result<Self, String> {
        let seq = v
            .get("seq")
            .and_then(|x| x.as_u64())
            .ok_or_else(|| "trace record missing integer seq".to_string())?;
        let kind = v
            .get("kind")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "trace record missing kind".to_string())?
            .to_string();
        let payload = v
            .get("payload")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "trace record missing payload".to_string())?
            .to_string();
        let prev = v
            .get("prev")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "trace record missing prev".to_string())?
            .to_string();
        let hash = v
            .get("hash")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "trace record missing hash".to_string())?
            .to_string();
        Ok(TraceRecord {
            seq,
            kind,
            payload,
            prev,
            hash,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofTrace {
    pub records: Vec<TraceRecord>,
}

impl Default for ProofTrace {
    fn default() -> Self {
        Self::new()
    }
}

impl ProofTrace {
    pub fn new() -> Self {
        ProofTrace {
            records: Vec::new(),
        }
    }

    pub fn append(&mut self, kind: &str, payload: &str) -> String {
        let prev = self
            .records
            .last()
            .map(|r| r.hash.clone())
            .unwrap_or_else(genesis_hash);
        let seq = self.records.len() as u64 + 1;
        let hash = record_hash(seq, kind, payload, &prev);
        self.records.push(TraceRecord {
            seq,
            kind: kind.to_string(),
            payload: payload.to_string(),
            prev,
            hash: hash.clone(),
        });
        hash
    }

    pub fn verify(&self) -> Result<(), String> {
        let mut expected_prev = genesis_hash();
        for (idx, rec) in self.records.iter().enumerate() {
            let expected_seq = idx as u64 + 1;
            if rec.seq != expected_seq {
                return Err(format!(
                    "record {} has seq {} (expected {})",
                    idx, rec.seq, expected_seq
                ));
            }
            if rec.prev != expected_prev {
                return Err(format!("record {} prev hash mismatch", rec.seq));
            }
            let recomputed = record_hash(rec.seq, &rec.kind, &rec.payload, &rec.prev);
            if recomputed != rec.hash {
                return Err(format!("record {} hash mismatch", rec.seq));
            }
            expected_prev = rec.hash.clone();
        }
        Ok(())
    }

    pub fn head(&self) -> String {
        self.records
            .last()
            .map(|r| r.hash.clone())
            .unwrap_or_else(genesis_hash)
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for rec in &self.records {
            out.push_str(&json::stringify(&rec.to_json()));
            out.push('\n');
        }
        out
    }

    pub fn to_json(&self) -> Value {
        let records: Vec<Value> = self.records.iter().map(|r| r.to_json()).collect();
        let body = Value::obj(vec![
            ("head", Value::Str(self.head())),
            ("records", Value::Arr(records)),
            ("records_count", Value::Int(self.records.len() as i64)),
        ]);
        let export_hash = sha256_hex(json::stringify(&body).as_bytes());
        let mut pairs = match body {
            Value::Obj(map) => map.into_iter().collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        pairs.push(("export_hash".to_string(), Value::Str(export_hash)));
        pairs.push((
            "valid".to_string(),
            Value::Bool(self.verify().is_ok()),
        ));
        Value::Obj(pairs.into_iter().collect())
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let mut records = Vec::new();
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let value = json::parse(trimmed)
                .map_err(|e| format!("trace line {}: {}", idx + 1, e))?;
            let rec = TraceRecord::from_json(&value)
                .map_err(|e| format!("trace line {}: {}", idx + 1, e))?;
            records.push(rec);
        }
        Ok(ProofTrace { records })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_append_and_verify() {
        let mut t = ProofTrace::new();
        let h1 = t.append("init", "hello");
        let h2 = t.append("tick", r#"{"n":1}"#);
        assert_ne!(h1, h2);
        assert_eq!(t.records.len(), 2);
        assert_eq!(t.records[0].prev, genesis_hash());
        assert_eq!(t.records[1].prev, h1);
        assert_eq!(t.head(), h2);
        assert!(t.verify().is_ok());
    }

    #[test]
    fn tamper_is_detected() {
        let mut t = ProofTrace::new();
        t.append("a", "one");
        t.append("b", "two");
        t.records[1].payload = "changed".to_string();
        assert!(t.verify().is_err());
    }

    #[test]
    fn roundtrip_text() {
        let mut t = ProofTrace::new();
        t.append("init", "x|y\nz");
        t.append("evt", "payload with \"quotes\"");
        let text = t.to_text();
        let parsed = ProofTrace::from_text(&text).unwrap();
        assert_eq!(parsed, t);
        assert!(parsed.verify().is_ok());
        assert_eq!(parsed.to_text(), text);
    }

    #[test]
    fn export_json_is_deterministic() {
        let mut t = ProofTrace::new();
        t.append("init", "hello");
        t.append("tick", r#"{"n":1}"#);
        let a = json::stringify(&t.to_json());
        let b = json::stringify(&t.to_json());
        assert_eq!(a, b);
        let v = json::parse(&a).unwrap();
        assert_eq!(v.get("records_count").unwrap().as_u64(), Some(2));
        assert_eq!(v.get("head").unwrap().as_str(), Some(t.head().as_str()));
        assert!(matches!(v.get("valid"), Some(Value::Bool(true))));
        assert_eq!(v.get("export_hash").unwrap().as_str().unwrap().len(), 64);
        let mut bad = t.clone();
        bad.records[0].payload = "tampered".to_string();
        let bv = bad.to_json();
        assert!(matches!(bv.get("valid"), Some(Value::Bool(false))));
    }

    #[test]
    fn hash_is_stable() {
        let h = record_hash(1, "k", "p", &genesis_hash());
        assert_eq!(h.len(), 64);
        assert_eq!(h, record_hash(1, "k", "p", &genesis_hash()));
    }
}
