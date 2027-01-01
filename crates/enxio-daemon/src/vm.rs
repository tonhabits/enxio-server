//! Version manager for ENXIO-SERVER (`enxio vm` / `enxio-launcher`).
//!
//! Layout under `<home>` (default `~/.enxio`, override with `ENXIO_HOME` or `--home`):
//!   versions/<version>/   installed binaries + VERSION + SHA256SUMS.txt
//!   versions.json         index: active version + per-version binary hashes
//!   current               text file with the active version
//!   data/                 user data — never modified or removed by version operations

use enxio_core::json::{self, Value};
use enxio_core::sha256::sha256_hex;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const BIN_NAMES: [&str; 4] = ["enxio", "enxio-serverd", "enxio-app", "enxio-launcher"];
pub const EXTRA_FILES: [&str; 2] = ["VERSION", "SHA256SUMS.txt"];

pub fn default_home() -> PathBuf {
    if let Ok(v) = std::env::var("ENXIO_HOME") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    let base = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join(".enxio")
}

pub fn valid_version(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 32
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionEntry {
    pub version: String,
    pub active: bool,
    pub path: PathBuf,
    pub binaries: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    pub version: String,
    pub active: String,
    pub copied: Vec<String>,
    pub hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct Index {
    active: Option<String>,
    versions: BTreeMap<String, BTreeMap<String, String>>,
}

pub struct Vm {
    pub home: PathBuf,
}

impl Vm {
    pub fn new(home: PathBuf) -> Self {
        Vm { home }
    }

    pub fn versions_dir(&self) -> PathBuf {
        self.home.join("versions")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.home.join("data")
    }

    fn index_path(&self) -> PathBuf {
        self.home.join("versions.json")
    }

    fn current_path(&self) -> PathBuf {
        self.home.join("current")
    }

    fn load_index(&self) -> Result<Index, String> {
        let path = self.index_path();
        if !path.exists() {
            return Ok(Index {
                active: None,
                versions: BTreeMap::new(),
            });
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("read {}: {}", path.display(), e))?;
        let value = json::parse(&text).map_err(|e| format!("parse {}: {}", path.display(), e))?;
        let active = value
            .get("active")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let mut versions = BTreeMap::new();
        if let Some(map) = value.get("versions").and_then(|v| v.as_obj()) {
            for (ver, entry) in map {
                let mut bins = BTreeMap::new();
                if let Some(b) = entry.get("binaries").and_then(|v| v.as_obj()) {
                    for (name, hash) in b {
                        if let Some(h) = hash.as_str() {
                            bins.insert(name.clone(), h.to_string());
                        }
                    }
                }
                versions.insert(ver.clone(), bins);
            }
        }
        Ok(Index { active, versions })
    }

    fn save_index(&self, idx: &Index) -> Result<(), String> {
        fs::create_dir_all(&self.home).map_err(|e| format!("create {}: {}", self.home.display(), e))?;
        let mut versions = BTreeMap::new();
        for (ver, bins) in &idx.versions {
            let mut bin_map = BTreeMap::new();
            for (name, hash) in bins {
                bin_map.insert(name.clone(), Value::Str(hash.clone()));
            }
            versions.insert(
                ver.clone(),
                Value::obj(vec![("binaries", Value::Obj(bin_map))]),
            );
        }
        let root = Value::obj(vec![
            (
                "active",
                match &idx.active {
                    Some(a) => Value::Str(a.clone()),
                    None => Value::Null,
                },
            ),
            ("versions", Value::Obj(versions)),
        ]);
        fs::write(self.index_path(), format!("{}\n", json::stringify(&root)))
            .map_err(|e| format!("write index: {}", e))?;
        match &idx.active {
            Some(a) => {
                fs::write(self.current_path(), format!("{}\n", a))
                    .map_err(|e| format!("write current: {}", e))?;
            }
            None => {
                let _ = fs::remove_file(self.current_path());
            }
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<VersionEntry>, String> {
        let idx = self.load_index()?;
        let mut out = Vec::new();
        for (ver, bins) in &idx.versions {
            out.push(VersionEntry {
                version: ver.clone(),
                active: idx.active.as_deref() == Some(ver.as_str()),
                path: self.versions_dir().join(ver),
                binaries: bins.clone(),
            });
        }
        Ok(out)
    }

    pub fn current(&self) -> Result<Option<String>, String> {
        Ok(self.load_index()?.active)
    }

    fn read_source_version(source: &Path, as_version: Option<&str>) -> Result<String, String> {
        let ver = match as_version {
            Some(v) => v.trim().to_string(),
            None => {
                let vf = source.join("VERSION");
                let text = fs::read_to_string(&vf).map_err(|_| {
                    format!(
                        "source {} has no VERSION file (pass --as <version>)",
                        source.display()
                    )
                })?;
                text.trim().to_string()
            }
        };
        if !valid_version(&ver) {
            return Err(format!(
                "invalid version {:?} (allowed: ascii alnum, '.', '-', '_', max 32 chars)",
                ver
            ));
        }
        Ok(ver)
    }

    /// Verify a source directory's SHA256SUMS.txt (if present) before installing.
    /// Returns the number of verified entries (0 when no sums file exists).
    pub fn verify_source_sums(source: &Path) -> Result<usize, String> {
        let sums = source.join("SHA256SUMS.txt");
        if !sums.is_file() {
            return Ok(0);
        }
        let text = fs::read_to_string(&sums)
            .map_err(|e| format!("read {}: {}", sums.display(), e))?;
        let mut verified = 0usize;
        for (idx, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(2, char::is_whitespace);
            let expected = parts.next().unwrap_or("").to_ascii_lowercase();
            let rel = parts.next().unwrap_or("").trim().trim_start_matches("./");
            if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!(
                    "{} line {}: invalid SHA-256 entry",
                    sums.display(),
                    idx + 1
                ));
            }
            if rel.is_empty() {
                return Err(format!("{} line {}: missing file path", sums.display(), idx + 1));
            }
            let file = source.join(rel);
            let bytes = fs::read(&file).map_err(|_| {
                format!(
                    "source checksum file lists {} but the file is missing",
                    rel
                )
            })?;
            let actual = sha256_hex(&bytes);
            if actual != expected {
                return Err(format!(
                    "source checksum mismatch for {}: expected {}, got {}",
                    rel, expected, actual
                ));
            }
            verified += 1;
        }
        Ok(verified)
    }

    /// Recompute SHA-256 of every installed file recorded in versions.json.
    pub fn verify_version(&self, version: &str) -> Result<usize, String> {
        let idx = self.load_index()?;
        let bins = idx
            .versions
            .get(version)
            .ok_or_else(|| format!("version {} is not installed", version))?;
        if bins.is_empty() {
            return Err(format!("version {} has no recorded hashes", version));
        }
        let dir = self.versions_dir().join(version);
        let mut count = 0usize;
        for (name, expected) in bins {
            let path = dir.join(name);
            let bytes = fs::read(&path)
                .map_err(|_| format!("installed file missing for {}: {}", version, name))?;
            let actual = sha256_hex(&bytes);
            if &actual != expected {
                return Err(format!(
                    "integrity check failed for {}: expected {}, got {}",
                    path.display(),
                    expected,
                    actual
                ));
            }
            count += 1;
        }
        Ok(count)
    }

    pub fn verify_all(&self) -> Result<Vec<(String, usize)>, String> {
        let idx = self.load_index()?;
        let mut out = Vec::new();
        for version in idx.versions.keys() {
            let n = self.verify_version(version)?;
            out.push((version.clone(), n));
        }
        Ok(out)
    }

    fn copy_from_source(&self, version: &str, source: &Path) -> Result<(Vec<String>, BTreeMap<String, String>), String> {
        if !source.is_dir() {
            return Err(format!("source {} is not a directory", source.display()));
        }
        let mut to_copy: Vec<String> = Vec::new();
        for name in BIN_NAMES {
            let p = source.join(name);
            let p_exe = source.join(format!("{}.exe", name));
            if p.is_file() {
                to_copy.push(name.to_string());
            } else if p_exe.is_file() {
                to_copy.push(format!("{}.exe", name));
            }
        }
        if to_copy.is_empty() {
            return Err(format!(
                "source {} contains none of: {}",
                source.display(),
                BIN_NAMES.join(", ")
            ));
        }
        for extra in EXTRA_FILES {
            if source.join(extra).is_file() {
                to_copy.push(extra.to_string());
            }
        }
        let target_dir = self.versions_dir().join(version);
        if target_dir.exists() {
            fs::remove_dir_all(&target_dir)
                .map_err(|e| format!("clear {}: {}", target_dir.display(), e))?;
        }
        fs::create_dir_all(&target_dir)
            .map_err(|e| format!("create {}: {}", target_dir.display(), e))?;
        let mut hashes = BTreeMap::new();
        for name in &to_copy {
            let src = source.join(name);
            let dst = target_dir.join(name);
            fs::copy(&src, &dst).map_err(|e| format!("copy {}: {}", name, e))?;
            let bytes = fs::read(&dst).map_err(|e| format!("read {}: {}", dst.display(), e))?;
            hashes.insert(name.clone(), sha256_hex(&bytes));
        }
        if !target_dir.join("VERSION").exists() {
            fs::write(target_dir.join("VERSION"), format!("{}\n", version))
                .map_err(|e| format!("write VERSION: {}", e))?;
            hashes.insert("VERSION".to_string(), sha256_hex(format!("{}\n", version).as_bytes()));
        }
        Ok((to_copy, hashes))
    }

    pub fn install(&self, source: &Path, as_version: Option<&str>, force: bool) -> Result<InstallReport, String> {
        let version = Self::read_source_version(source, as_version)?;
        let idx = self.load_index()?;
        if idx.versions.contains_key(&version) && !force {
            return Err(format!(
                "version {} is already installed (use `enxio vm reinstall {} --from <dir>` or pass --force)",
                version, version
            ));
        }
        Self::verify_source_sums(source)?;
        let (copied, hashes) = self.copy_from_source(&version, source)?;
        let mut idx = idx;
        idx.versions.insert(version.clone(), hashes.clone());
        if idx.active.is_none() {
            idx.active = Some(version.clone());
        }
        self.save_index(&idx)?;
        Ok(InstallReport {
            version,
            active: idx.active.unwrap_or_default(),
            copied,
            hashes,
        })
    }

    pub fn use_version(&self, version: &str) -> Result<(), String> {
        let mut idx = self.load_index()?;
        if !idx.versions.contains_key(version) {
            return Err(format!(
                "version {} is not installed (installed: {})",
                version,
                idx.versions.keys().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        idx.active = Some(version.to_string());
        self.save_index(&idx)
    }

    pub fn reinstall(&self, version: &str, source: &Path) -> Result<InstallReport, String> {
        let idx = self.load_index()?;
        if !idx.versions.contains_key(version) {
            return Err(format!("version {} is not installed; use `enxio vm install` first", version));
        }
        let src_version = Self::read_source_version(source, Some(version))?;
        if src_version != version {
            return Err(format!(
                "source version {} does not match reinstall target {}",
                src_version, version
            ));
        }
        Self::verify_source_sums(source)?;
        let (copied, hashes) = self.copy_from_source(version, source)?;
        let mut idx = idx;
        idx.versions.insert(version.to_string(), hashes.clone());
        self.save_index(&idx)?;
        Ok(InstallReport {
            version: version.to_string(),
            active: idx.active.unwrap_or_default(),
            copied,
            hashes,
        })
    }

    pub fn remove(&self, version: &str) -> Result<(), String> {
        let mut idx = self.load_index()?;
        if idx.active.as_deref() == Some(version) {
            return Err(format!(
                "version {} is active; switch to another version first (`enxio vm use <version>`)",
                version
            ));
        }
        if !idx.versions.contains_key(version) {
            return Err(format!("version {} is not installed", version));
        }
        let dir = self.versions_dir().join(version);
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| format!("remove {}: {}", dir.display(), e))?;
        }
        idx.versions.remove(version);
        self.save_index(&idx)
    }

    /// Summary of user data under `<home>/data` (never touched by version operations).
    pub fn data_info(&self) -> Result<(PathBuf, usize, u64), String> {
        let dir = self.data_dir();
        let mut files = 0usize;
        let mut bytes = 0u64;
        if dir.is_dir() {
            collect_data(&dir, &mut files, &mut bytes)?;
        }
        Ok((dir, files, bytes))
    }

    pub fn binary_path(&self, version: &str, bin: &str) -> PathBuf {
        let dir = self.versions_dir().join(version);
        let plain = dir.join(bin);
        if plain.is_file() {
            return plain;
        }
        let exe = dir.join(format!("{}.exe", bin));
        if exe.is_file() {
            return exe;
        }
        plain
    }
}

fn collect_data(dir: &Path, files: &mut usize, bytes: &mut u64) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("read {}: {}", dir.display(), e))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_data(&p, files, bytes)?;
        } else if let Ok(meta) = entry.metadata() {
            *files += 1;
            *bytes += meta.len();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("enxio-vm-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_source(root: &Path, version: &str, content: &str) -> PathBuf {
        let dir = root.join(format!("src-{}", version));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("VERSION"), format!("{}\n", version)).unwrap();
        fs::write(dir.join("enxio"), content).unwrap();
        fs::write(dir.join("enxio-serverd"), content).unwrap();
        fs::write(dir.join("enxio-app"), content).unwrap();
        dir
    }

    #[test]
    fn install_list_use_reinstall_preserve_data() {
        let root = tmp("basic");
        let home = root.join("home");
        let vm = Vm::new(home.clone());
        fs::create_dir_all(vm.data_dir()).unwrap();
        fs::write(vm.data_dir().join("user.json"), r#"{"keep":true}"#).unwrap();

        let s1 = make_source(&root, "0.9.0", "bin-v1");
        let rep = vm.install(&s1, None, false).unwrap();
        assert_eq!(rep.version, "0.9.0");
        assert_eq!(rep.active, "0.9.0");
        assert!(rep.copied.contains(&"enxio".to_string()));
        assert!(vm.binary_path("0.9.0", "enxio").is_file());
        assert_eq!(vm.current().unwrap(), Some("0.9.0".to_string()));
        let list = vm.list().unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].active);

        let s2 = make_source(&root, "1.0.0", "bin-v2");
        vm.install(&s2, None, false).unwrap();
        assert_eq!(vm.current().unwrap(), Some("0.9.0".to_string()));
        vm.use_version("1.0.0").unwrap();
        assert_eq!(vm.current().unwrap(), Some("1.0.0".to_string()));

        let before = fs::read(vm.binary_path("0.9.0", "enxio")).unwrap();
        let s1b = make_source(&root, "0.9.0", "bin-v1-reinstalled");
        let rep = vm.reinstall("0.9.0", &s1b).unwrap();
        assert_eq!(rep.version, "0.9.0");
        assert_eq!(rep.active, "1.0.0");
        let after = fs::read(vm.binary_path("0.9.0", "enxio")).unwrap();
        assert_ne!(before, after);
        assert_eq!(
            fs::read_to_string(vm.data_dir().join("user.json")).unwrap(),
            r#"{"keep":true}"#
        );
        assert_eq!(vm.data_info().unwrap().1, 1);

        assert!(vm.remove("1.0.0").is_err());
        vm.remove("0.9.0").unwrap();
        assert_eq!(vm.list().unwrap().len(), 1);
        assert_eq!(
            fs::read_to_string(vm.data_dir().join("user.json")).unwrap(),
            r#"{"keep":true}"#
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_duplicate_invalid_and_missing_binary() {
        let root = tmp("reject");
        let vm = Vm::new(root.join("home"));
        let s1 = make_source(&root, "0.9.0", "bin");
        vm.install(&s1, None, false).unwrap();
        assert!(vm.install(&s1, None, false).is_err());
        assert!(vm.install(&s1, None, true).is_ok());

        let bad = root.join("bad");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("VERSION"), "bad version!\n").unwrap();
        fs::write(bad.join("enxio"), "x").unwrap();
        assert!(vm.install(&bad, None, false).is_err());

        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        fs::write(empty.join("VERSION"), "2.0.0\n").unwrap();
        assert!(vm.install(&empty, None, false).is_err());

        assert!(vm.use_version("9.9.9").is_err());
        assert!(vm.reinstall("9.9.9", &s1).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn verifies_source_sums_and_installed_hashes() {
        let root = tmp("verify");
        let vm = Vm::new(root.join("home"));
        let s = make_source(&root, "0.9.0", "bin-v1");
        // good SHA256SUMS.txt
        let h = sha256_hex(b"bin-v1");
        fs::write(
            s.join("SHA256SUMS.txt"),
            format!("{}  enxio\n{}  enxio-app\n{}  enxio-serverd\n", h, h, h),
        )
        .unwrap();
        vm.install(&s, None, false).unwrap();
        assert_eq!(vm.verify_version("0.9.0").unwrap(), 5);
        assert_eq!(vm.verify_all().unwrap().len(), 1);

        // tamper installed binary -> verify fails
        fs::write(vm.binary_path("0.9.0", "enxio"), "tampered").unwrap();
        let err = vm.verify_version("0.9.0").unwrap_err();
        assert!(err.contains("integrity check failed"));

        // bad source sums -> install rejected
        let bad = make_source(&root, "1.0.0", "bin-v2");
        fs::write(
            bad.join("SHA256SUMS.txt"),
            format!("{}  enxio\n", sha256_hex(b"different")),
        )
        .unwrap();
        let err = vm.install(&bad, None, false).unwrap_err();
        assert!(err.contains("source checksum mismatch"));

        // missing listed file -> rejected
        let missing = make_source(&root, "1.1.0", "bin-v3");
        fs::write(
            missing.join("SHA256SUMS.txt"),
            format!("{}  docs/ghost.md\n", sha256_hex(b"x")),
        )
        .unwrap();
        let err = vm.install(&missing, None, false).unwrap_err();
        assert!(err.contains("missing"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn install_with_as_version() {
        let root = tmp("as");
        let vm = Vm::new(root.join("home"));
        let s = make_source(&root, "0.9.0", "bin");
        let rep = vm.install(&s, Some("custom-1"), false).unwrap();
        assert_eq!(rep.version, "custom-1");
        assert_eq!(vm.current().unwrap(), Some("custom-1".to_string()));
        let _ = fs::remove_dir_all(&root);
    }
}
