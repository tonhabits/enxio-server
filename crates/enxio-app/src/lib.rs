//! ENXIO-APP: dashboard for ENXIO-SERVER.
//!
//! Modes:
//! - `--gui` (default on Windows and on Linux when a display is available): native
//!   desktop window (Win32 GDI on Windows, X11 on Linux), no console window on Windows.
//! - `--once`: print a single deterministic text frame (CI / smoke).
//! - `--tui` (default on a terminal without display): interactive terminal dashboard.
//! - `--version`, `--help`: text info.
//!
//! Fatal errors are always logged to `~/.enxio/logs/enxio-app.log` (or `$ENXIO_HOME`),
//! printed to stderr, and shown in a native dialog on Windows.

pub mod icon_rgba;

#[cfg(target_os = "linux")]
mod gui_x11;
#[cfg(windows)]
mod gui_win32;

use enxio_core::json::{self, Value};
use enxio_core::trace::ProofTrace;
use enxio_core::VERSION;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_USAGE: &str = "\
enxio-app — ENXIO-SERVER dashboard

USAGE:
  enxio-app [--gui] [--state-dir <dir>] [--theme dark|light] [--font-scale 0..2]
            [--page overview|fleet|audit|help] [--gui-exit-after-ms <ms>]
  enxio-app --once [--state-dir <dir>] [--page overview|fleet|audit|help]
  enxio-app --tui [--state-dir <dir>]
  enxio-app --version
  enxio-app --help

MODES:
  --gui                   native desktop window (Linux X11 / Windows Win32); default when
                          a display is available (always default on Windows)
  --once                  print one deterministic text frame (overview, fleet, audit,
                          or help with --page) and exit (CI/smoke)
  --tui                   interactive terminal dashboard ([r] refresh, [q] quit)
  --gui-exit-after-ms N   close the GUI window automatically after N ms (smoke tests)
  --theme dark|light      color theme (saved to ~/.enxio/ui.json when toggled with T)
  --font-scale 0|1|2      small / normal / large text (also +/- keys)
  --page overview|fleet|audit|help  initial view (Tab cycles overview -> fleet ->
                              audit -> help; keys O / F / A / H jump directly)

KEYS (GUI): Tab view | O/F/A/H overview/fleet/audit/help | T theme | +/- text size | R refresh | Q / Esc quit

Logs: ~/.enxio/logs/enxio-app.log (override home with ENXIO_HOME).
";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiPrefs {
    pub theme: String,
    pub font_scale: u32,
}

impl Default for UiPrefs {
    fn default() -> Self {
        UiPrefs {
            theme: "dark".to_string(),
            font_scale: 1,
        }
    }
}

pub fn prefs_path() -> PathBuf {
    enxio_home().join("ui.json")
}

pub fn load_prefs() -> UiPrefs {
    let path = prefs_path();
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(v) = json::parse(&text) {
            let theme = match v.get("theme").and_then(|x| x.as_str()) {
                Some("light") => "light",
                _ => "dark",
            };
            let scale = v
                .get("font_scale")
                .and_then(|x| x.as_u64())
                .map(|n| n.min(2) as u32)
                .unwrap_or(1);
            return UiPrefs {
                theme: theme.to_string(),
                font_scale: scale,
            };
        }
    }
    UiPrefs::default()
}

pub fn save_prefs(prefs: &UiPrefs) {
    let path = prefs_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let v = Value::obj(vec![
        ("theme", Value::Str(prefs.theme.clone())),
        ("font_scale", Value::Int(prefs.font_scale as i64)),
    ]);
    let _ = fs::write(path, format!("{}\n", json::stringify(&v)));
}

pub fn next_theme(theme: &str) -> String {
    if theme == "dark" {
        "light".to_string()
    } else {
        "dark".to_string()
    }
}

pub fn cycle_font_scale(scale: u32, delta: i32) -> u32 {
    (scale as i32 + delta).clamp(0, 2) as u32
}

/// Direct view shortcuts: O = overview, F = fleet, A = audit, H = help (case-insensitive).
pub fn page_for_key(key: char) -> Option<&'static str> {
    match key.to_ascii_lowercase() {
        'o' => Some("overview"),
        'f' => Some("fleet"),
        'a' => Some("audit"),
        'h' => Some("help"),
        _ => None,
    }
}

/// Map an X11 keysym to a view name: O/o, F/f, A/a, H/h (OPE-23: dispatch is tested here).
pub fn page_for_keysym(ks: u64) -> Option<&'static str> {
    match ks {
        0x6f | 0x4f => Some("overview"),
        0x66 | 0x46 => Some("fleet"),
        0x61 | 0x41 => Some("audit"),
        0x68 | 0x48 => Some("help"),
        _ => None,
    }
}

/// Map a Windows virtual-key code to a view name: VK_O, VK_F, VK_A, VK_H.
pub fn page_for_vk(vk: usize) -> Option<&'static str> {
    match vk {
        0x4F => Some("overview"),
        0x46 => Some("fleet"),
        0x41 => Some("audit"),
        0x48 => Some("help"),
        _ => None,
    }
}

pub fn next_page(page: &str) -> String {
    match page {
        "overview" => "fleet".to_string(),
        "fleet" => "audit".to_string(),
        "audit" => "help".to_string(),
        _ => "overview".to_string(),
    }
}

pub fn help_lines() -> Vec<String> {
    vec![
        "ENXIO-SERVER - help & about".to_string(),
        "Keys : Tab switch view | T theme | +/- text size | R refresh | Q/Esc quit".to_string(),
        "Jump : O overview | F fleet | A audit | H help (same as Tab cycle)".to_string(),
        "View : Tab cycles overview (daemon + trace) -> fleet -> audit -> help".to_string(),
        "Fleet: spec.json + inventory.json in state dir -> capacity, quota, ports, nodes, attest".to_string(),
        "Audit: spec.json + inventory.json + daemon.trace -> audit_hash (same as CLI audit)".to_string(),
        "V1   : Exodus Router - opt-in VPS inventory, manifests, capsules".to_string(),
        "V2   : Engineered VPS - declarative capacity/OS/ports, 100 TB cap, SIMULATION".to_string(),
        "Core : deterministic zero-LLM, SHA-256 proof trace, FAKTA vs SIMULASI".to_string(),
        "Tools: enxio spec/diff/quota --json | router | capsule | trace | vm".to_string(),
        format!("Logs : {}", enxio_home().join("logs").join("enxio-app.log").display()),
        format!("Prefs: {}", prefs_path().display()),
    ]
}

fn read_state_json(state_dir: &Path, name: &str) -> Option<Value> {
    let text = fs::read_to_string(state_dir.join(name)).ok()?;
    json::parse(&text).ok()
}

/// Fleet view: reads `spec.json` and `inventory.json` from the state dir and renders a
/// deterministic ASCII summary (capacity, quota, ports, nodes, attestation). Read-only.
pub fn fleet_lines(state_dir: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push("ENXIO-SERVER - fleet view".to_string());
    match read_state_json(state_dir, "spec.json").map(|v| enxio_core::spec::parse_specs(&v)) {
        Some(Ok(specs)) => {
            let quota = enxio_core::spec::fleet_quota(&specs);
            let first = &specs[0];
            lines.push(format!(
                "spec     : {} ({} specs) os={} claim={}",
                first.name,
                specs.len(),
                first.os.as_string(),
                first.claim_class()
            ));
            lines.push(format!(
                "capacity : disk={} GB ram={} GB vram={} GB nvme={} GB",
                first.capacity.disk_gb,
                first.capacity.ram_gb,
                first.capacity.vram_gb,
                first.capacity.nvme_gb
            ));
            lines.push(format!(
                "quota    : disk={} GB ram={} GB vram={} GB nvme={} GB over_target={}",
                quota.quota.disk_gb,
                quota.quota.ram_gb,
                quota.quota.vram_gb,
                quota.quota.nvme_gb,
                quota.over_target
            ));
            let ports: Vec<String> = first
                .ports
                .iter()
                .map(|p| format!("{}:{}:{}/{}", p.name, p.mode, p.port, p.protocol))
                .collect();
            lines.push(format!(
                "ports    : {}",
                if ports.is_empty() { "-".to_string() } else { ports.join(", ") }
            ));
            lines.push(format!("spec_hash: {}", short(&first.spec_hash())));
            lines.push(format!("fleet    : {}", short(&quota.fleet_hash)));
        }
        Some(Err(e)) => lines.push(format!("spec     : invalid ({})", e)),
        None => lines.push(
            "spec     : no spec.json in state dir (copy a spec there to see fleet data)"
                .to_string(),
        ),
    }
    match read_state_json(state_dir, "inventory.json")
        .map(|v| enxio_router::Inventory::from_json(&v))
    {
        Some(Ok(inv)) => {
            let errors = inv.validate();
            if errors.is_empty() {
                let active = inv.nodes.iter().filter(|n| n.status == "active").count();
                let idle = inv.nodes.iter().filter(|n| n.status == "idle").count();
                let retired = inv.nodes.iter().filter(|n| n.status == "retired").count();
                lines.push(format!(
                    "inventory: {} nodes (active={} idle={} retired={})",
                    inv.nodes.len(),
                    active,
                    idle,
                    retired
                ));
                lines.push(format!("attest   : {}", short(&inv.attestation())));
                let sorted = inv.sorted();
                for node in sorted.nodes.iter().take(6) {
                    lines.push(format!(
                        "node     : {} {} [{}]",
                        node.id,
                        node.status,
                        node.tags.join(",")
                    ));
                }
                if sorted.nodes.len() > 6 {
                    lines.push(format!("node     : ... {} more", sorted.nodes.len() - 6));
                }
            } else {
                lines.push(format!("inventory: invalid ({})", errors[0]));
            }
        }
        Some(Err(e)) => lines.push(format!("inventory: invalid ({})", e)),
        None => lines.push(
            "inventory: no inventory.json in state dir (opt-in manifest required)".to_string(),
        ),
    }
    lines.push("reality  : SIMULATION - descriptive only, no network probe, no secrets".to_string());
    lines
}

/// Audit view: deterministic cross-vision report from the state dir
/// (`spec.json` + `inventory.json` + optional `daemon.trace`). Its `audit_hash`
/// is identical to `enxio audit --state-dir <dir> --json`. Read-only.
pub fn audit_lines(state_dir: &Path) -> Vec<String> {
    let mut lines = vec!["ENXIO-SERVER - audit view".to_string()];
    let specs = match read_state_json(state_dir, "spec.json")
        .map(|v| enxio_core::spec::parse_specs(&v))
    {
        Some(Ok(specs)) => {
            let errors: Vec<String> = specs.iter().flat_map(|s| s.validate()).collect();
            if errors.is_empty() {
                let quota = enxio_core::spec::fleet_quota(&specs);
                let first = &specs[0];
                lines.push(format!(
                    "spec     : {} ({} specs) os={} claim={}",
                    first.name,
                    specs.len(),
                    first.os.as_string(),
                    first.claim_class()
                ));
                lines.push(format!("spec_hash: {}", first.spec_hash()));
                lines.push(format!("fleet    : {}", quota.fleet_hash));
                lines.push(format!(
                    "quota    : disk={} GB ram={} GB vram={} GB nvme={} GB over_target={}",
                    quota.quota.disk_gb,
                    quota.quota.ram_gb,
                    quota.quota.vram_gb,
                    quota.quota.nvme_gb,
                    quota.over_target
                ));
                Some(specs)
            } else {
                lines.push(format!("spec     : invalid ({})", errors[0]));
                None
            }
        }
        Some(Err(e)) => {
            lines.push(format!("spec     : invalid ({})", e));
            None
        }
        None => {
            lines.push("spec     : no spec.json in state dir (copy a spec there to audit)".to_string());
            None
        }
    };
    let inventory = match read_state_json(state_dir, "inventory.json")
        .map(|v| enxio_router::Inventory::from_json(&v))
    {
        Some(Ok(inv)) => {
            let errors = inv.validate();
            if errors.is_empty() {
                let active = inv.nodes.iter().filter(|n| n.status == "active").count();
                let idle = inv.nodes.iter().filter(|n| n.status == "idle").count();
                let retired = inv.nodes.iter().filter(|n| n.status == "retired").count();
                let opt_in = inv.nodes.iter().filter(|n| n.consent.opt_in).count();
                lines.push(format!(
                    "inventory: {} nodes (active={} idle={} retired={}) opt_in={}",
                    inv.nodes.len(),
                    active,
                    idle,
                    retired,
                    opt_in
                ));
                lines.push(format!("attest   : {}", inv.attestation()));
                Some(inv)
            } else {
                lines.push(format!("inventory: invalid ({})", errors[0]));
                None
            }
        }
        Some(Err(e)) => {
            lines.push(format!("inventory: invalid ({})", e));
            None
        }
        None => {
            lines.push("inventory: no inventory.json in state dir (opt-in manifest required)".to_string());
            None
        }
    };
    let trace_path = state_dir.join("daemon.trace");
    let mut trace_ok: Option<(usize, String)> = None;
    let mut trace_usable = true;
    if !trace_path.exists() {
        lines.push("trace    : absent (run enxio-serverd --state-dir <dir>)".to_string());
    } else {
        match fs::read_to_string(&trace_path) {
            Ok(text) => match ProofTrace::from_text(&text) {
                Ok(t) => match t.verify() {
                    Ok(_) => {
                        let head = t.head();
                        lines.push(format!("trace    : OK records={} head={}", t.records.len(), head));
                        trace_ok = Some((t.records.len(), head));
                    }
                    Err(e) => {
                        lines.push(format!("trace    : INVALID ({})", e));
                        trace_usable = false;
                    }
                },
                Err(e) => {
                    lines.push(format!("trace    : PARSE ERROR ({})", e));
                    trace_usable = false;
                }
            },
            Err(e) => {
                lines.push(format!("trace    : UNREADABLE ({})", e));
                trace_usable = false;
            }
        }
    }
    match (specs, inventory) {
        (Some(specs), Some(inv)) if trace_usable => {
            let body = enxio_daemon::audit_body(&specs, &inv, trace_ok);
            let hash = enxio_core::sha256::sha256_hex(json::stringify(&body).as_bytes());
            lines.push(format!("audit    : {}", hash));
        }
        _ => lines.push("audit    : unavailable (fix spec/inventory/trace above)".to_string()),
    }
    lines.push("reality  : SIMULATION - descriptive only, no network probe, no secrets".to_string());
    lines
}

pub fn page_lines(state_dir: &Path, page: &str) -> Vec<String> {
    match page {
        "help" => help_lines(),
        "fleet" => fleet_lines(state_dir),
        "audit" => audit_lines(state_dir),
        _ => dashboard_lines(state_dir),
    }
}

pub struct GuiOptions {
    pub theme: Option<String>,
    pub font_scale: Option<u32>,
    pub page: Option<String>,
    pub exit_after_ms: Option<u64>,
}

impl Default for GuiOptions {
    fn default() -> Self {
        GuiOptions {
            theme: None,
            font_scale: None,
            page: None,
            exit_after_ms: None,
        }
    }
}

impl GuiOptions {
    pub fn resolve(&self) -> (String, u32, String) {
        let prefs = load_prefs();
        let theme = self.theme.clone().unwrap_or(prefs.theme);
        let font_scale = self.font_scale.unwrap_or(prefs.font_scale).min(2);
        let page = self.page.clone().unwrap_or_else(|| "overview".to_string());
        (theme, font_scale, page)
    }
}

pub fn enxio_home() -> PathBuf {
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

pub fn log_line(msg: &str) {
    let dir = enxio_home().join("logs");
    let _ = fs::create_dir_all(&dir);
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{}] enxio-app: {}\n", secs, msg);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("enxio-app.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

fn emit(line: &str) {
    let mut out = io::stdout();
    let _ = out.write_all(line.as_bytes());
    let _ = out.write_all(b"\n");
    let _ = out.flush();
}

pub fn report_fatal(msg: &str) {
    log_line(&format!("FATAL {}", msg));
    let _ = writeln!(io::stderr(), "enxio-app: {}", msg);
    #[cfg(windows)]
    gui_win32::show_error_dialog("ENXIO-SERVER", msg);
}

fn has_display() -> bool {
    if cfg!(target_os = "linux") {
        let x = std::env::var("DISPLAY").unwrap_or_default();
        let w = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
        !x.trim().is_empty() || !w.trim().is_empty()
    } else {
        false
    }
}

fn read_heartbeat(state_dir: &Path) -> Option<Value> {
    let text = fs::read_to_string(state_dir.join("heartbeat.json")).ok()?;
    json::parse(&text).ok()
}

fn read_trace_summary(state_dir: &Path) -> String {
    let path = state_dir.join("daemon.trace");
    if !path.exists() {
        return "no trace".to_string();
    }
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return "trace unreadable".to_string(),
    };
    match ProofTrace::from_text(&text) {
        Ok(trace) => match trace.verify() {
            Ok(_) => format!(
                "OK records={} head={}",
                trace.records.len(),
                short(&trace.head())
            ),
            Err(e) => format!("INVALID ({})", e),
        },
        Err(e) => format!("PARSE ERROR ({})", e),
    }
}

fn short(hash: &str) -> String {
    if hash.len() > 12 {
        format!("{}...", &hash[..12])
    } else {
        hash.to_string()
    }
}

fn ascii_field(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_graphic() { c } else { '_' })
        .take(24)
        .collect()
}

/// Compact live status for the GUI footer: daemon heartbeat + trace verification.
pub fn status_line(state_dir: &Path) -> String {
    let daemon = match read_heartbeat(state_dir) {
        Some(hb) => {
            let tick = hb.get("tick").and_then(|x| x.as_u64()).unwrap_or(0);
            let status = hb.get("status").and_then(|x| x.as_str()).unwrap_or("unknown");
            format!("daemon={} tick={}", ascii_field(status), tick)
        }
        None => "daemon=absent".to_string(),
    };
    let trace_path = state_dir.join("daemon.trace");
    let trace = if !trace_path.exists() {
        "trace=none".to_string()
    } else {
        match fs::read_to_string(&trace_path) {
            Ok(text) => match ProofTrace::from_text(&text) {
                Ok(t) => match t.verify() {
                    Ok(_) => format!("trace=OK({})", t.records.len()),
                    Err(_) => "trace=INVALID".to_string(),
                },
                Err(_) => "trace=PARSE_ERROR".to_string(),
            },
            Err(_) => "trace=UNREADABLE".to_string(),
        }
    };
    format!("{}  {}", daemon, trace)
}

/// Footer line shared by both GUI backends: keys + live status.
pub fn footer_line(status: &str) -> String {
    format!(
        "[Tab] View  [O/F/A/H] Views  [T] Theme  [+/-] Text  [R] Refresh  [Q] Quit  |  {}",
        status
    )
}

/// ASCII-only dashboard content shared by the text frame and the native GUI.
pub fn dashboard_lines(state_dir: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    match read_heartbeat(state_dir) {
        Some(hb) => {
            let tick = hb.get("tick").and_then(|x| x.as_u64()).unwrap_or(0);
            let status = hb.get("status").and_then(|x| x.as_str()).unwrap_or("unknown");
            let inv = hb
                .get("inventory_hash")
                .and_then(|x| x.as_str())
                .unwrap_or("absent");
            let spec = hb.get("spec_hash").and_then(|x| x.as_str()).unwrap_or("absent");
            let head = hb.get("trace_head").and_then(|x| x.as_str()).unwrap_or("-");
            lines.push(format!("daemon   : {} (tick {})", status, tick));
            lines.push(format!("inventory: {}", short(inv)));
            lines.push(format!("spec     : {}", short(spec)));
            lines.push(format!("trace    : {}", short(head)));
        }
        None => {
            lines.push("daemon   : no heartbeat (run enxio-serverd --state-dir <dir>)".to_string());
        }
    }
    lines.push(format!("audit    : {}", read_trace_summary(state_dir)));
    lines.push("vision 1 : Exodus Router - opt-in VPS inventory, manifests, capsules".to_string());
    lines.push("vision 2 : Engineered VPS - virtual quotas, 100 TB target, SIMULATION".to_string());
    lines.push("core     : deterministic zero-LLM, SHA-256 proof trace (CSTLR-CPM)".to_string());
    lines
}

/// Deterministic text output for `--once`: overview frame, fleet, audit, or help view.
pub fn once_text(state_dir: &Path, page: &str) -> String {
    match page {
        "fleet" => format!("{}\n", fleet_lines(state_dir).join("\n")),
        "audit" => format!("{}\n", audit_lines(state_dir).join("\n")),
        "help" => format!("{}\n", help_lines().join("\n")),
        _ => render_frame(state_dir),
    }
}

pub fn render_frame(state_dir: &Path) -> String {
    let mut out = String::new();
    out.push_str("+--------------------------------------------------------------+\n");
    out.push_str(&format!("| {:<60} |\n", format!("ENXIO-SERVER v{}", VERSION)));
    out.push_str(&format!("| {:<60} |\n", "my vps, your vps, our vps(s)"));
    out.push_str("+--------------------------------------------------------------+\n");
    for line in dashboard_lines(state_dir) {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("--------------------------------------------------------------\n");
    out.push_str("[r] refresh   [q] quit\n");
    out
}

pub fn run_tui(state_dir: &Path) -> i32 {
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    loop {
        print!("{}", render_frame(state_dir));
        let _ = io::stdout().flush();
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let cmd = line.trim();
                if cmd == "q" || cmd == "quit" {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    0
}

#[cfg(target_os = "linux")]
fn run_gui(state_dir: &Path, opts: &GuiOptions) -> Result<(), String> {
    gui_x11::run(state_dir, opts)
}

#[cfg(windows)]
fn run_gui(state_dir: &Path, opts: &GuiOptions) -> Result<(), String> {
    gui_win32::run(state_dir, opts)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn run_gui(_state_dir: &Path, _opts: &GuiOptions) -> Result<(), String> {
    Err("native GUI is available on Linux (X11) and Windows only; use --once or --tui".to_string())
}

pub fn run_app(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--version" || a == "-V") {
        emit(&format!("enxio-app {}", VERSION));
        return 0;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        emit(APP_USAGE);
        return 0;
    }
    let mut state_dir = PathBuf::from(".enxio");
    let mut once = false;
    let mut tui = false;
    let mut gui = false;
    let mut opts = GuiOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--state-dir" => {
                if let Some(v) = args.get(i + 1) {
                    state_dir = PathBuf::from(v);
                    i += 2;
                    continue;
                } else {
                    let _ = writeln!(io::stderr(), "error: --state-dir requires a value");
                    return 2;
                }
            }
            "--once" => once = true,
            "--tui" => tui = true,
            "--gui" => gui = true,
            "--theme" => {
                if let Some(v) = args.get(i + 1) {
                    if v != "dark" && v != "light" {
                        let _ = writeln!(io::stderr(), "error: --theme must be dark or light");
                        return 2;
                    }
                    opts.theme = Some(v.clone());
                    i += 2;
                    continue;
                } else {
                    let _ = writeln!(io::stderr(), "error: --theme requires a value");
                    return 2;
                }
            }
            "--font-scale" => {
                if let Some(v) = args.get(i + 1) {
                    match v.parse::<u32>() {
                        Ok(n) if n <= 2 => opts.font_scale = Some(n),
                        _ => {
                            let _ = writeln!(io::stderr(), "error: --font-scale must be 0, 1, or 2");
                            return 2;
                        }
                    }
                    i += 2;
                    continue;
                } else {
                    let _ = writeln!(io::stderr(), "error: --font-scale requires a value");
                    return 2;
                }
            }
            "--page" => {
                if let Some(v) = args.get(i + 1) {
                    if v != "overview" && v != "fleet" && v != "audit" && v != "help" {
                        let _ = writeln!(
                            io::stderr(),
                            "error: --page must be overview, fleet, audit, or help"
                        );
                        return 2;
                    }
                    opts.page = Some(v.clone());
                    i += 2;
                    continue;
                } else {
                    let _ = writeln!(io::stderr(), "error: --page requires a value");
                    return 2;
                }
            }
            "--gui-exit-after-ms" => {
                if let Some(v) = args.get(i + 1) {
                    match v.parse::<u64>() {
                        Ok(n) => opts.exit_after_ms = Some(n),
                        Err(_) => {
                            let _ = writeln!(io::stderr(), "error: invalid --gui-exit-after-ms value {:?}", v);
                            return 2;
                        }
                    }
                    i += 2;
                    continue;
                } else {
                    let _ = writeln!(io::stderr(), "error: --gui-exit-after-ms requires a value");
                    return 2;
                }
            }
            other => {
                let _ = writeln!(io::stderr(), "error: unknown argument {:?}", other);
                return 2;
            }
        }
        i += 1;
    }
    if once {
        emit(&once_text(&state_dir, opts.page.as_deref().unwrap_or("overview")));
        return 0;
    }
    if tui {
        return run_tui(&state_dir);
    }
    let default_gui = gui || cfg!(windows) || has_display();
    if default_gui {
        log_line(&format!(
            "starting GUI state_dir={} display={:?}",
            state_dir.display(),
            std::env::var("DISPLAY").ok()
        ));
        match run_gui(&state_dir, &opts) {
            Ok(()) => return 0,
            Err(e) => {
                report_fatal(&format!("desktop GUI failed: {}", e));
                return 1;
            }
        }
    }
    if !io::stdin().is_terminal() {
        emit(&render_frame(&state_dir));
        return 0;
    }
    run_tui(&state_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_without_state_mentions_both_visions() {
        let dir = std::env::temp_dir().join("enxio-app-test-missing");
        let frame = render_frame(&dir);
        assert!(frame.contains("ENXIO-SERVER"));
        assert!(frame.contains("Exodus Router"));
        assert!(frame.contains("Engineered VPS"));
        assert!(frame.contains("SIMULATION"));
        assert!(frame.contains("no heartbeat"));
    }

    #[test]
    fn frame_reads_heartbeat() {
        let dir = std::env::temp_dir().join(format!("enxio-app-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        fs::write(
            dir.join("heartbeat.json"),
            r#"{"capsules":0,"inventory_hash":"abc","spec_hash":"def","status":"ok","tick":7,"trace_head":"0123456789abcdef"}"#,
        )
        .unwrap();
        let frame = render_frame(&dir);
        assert!(frame.contains("daemon   : ok (tick 7)"));
        assert!(frame.contains("0123456789ab"));
        let lines = dashboard_lines(&dir);
        assert!(lines.iter().all(|l| l.is_ascii()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn status_line_and_footer() {
        let dir = std::env::temp_dir().join("enxio-app-status-missing");
        let empty = status_line(&dir);
        assert_eq!(empty, "daemon=absent  trace=none");
        let dir2 = std::env::temp_dir().join(format!("enxio-app-status-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir2);
        fs::create_dir_all(&dir2).unwrap();
        fs::write(
            dir2.join("heartbeat.json"),
            r#"{"capsule":0,"status":"ok","tick":4,"trace_head":"00"}"#,
        )
        .unwrap();
        let mut trace = ProofTrace::new();
        trace.append("tick", "1");
        trace.append("tick", "2");
        fs::write(dir2.join("daemon.trace"), trace.to_text()).unwrap();
        let live = status_line(&dir2);
        assert!(live.contains("daemon=ok tick=4"));
        assert!(live.contains("trace=OK(2)"));
        let footer = footer_line(&live);
        assert!(footer.starts_with("[Tab] View"));
        assert!(footer.contains("|  daemon=ok tick=4  trace=OK(2)"));
        assert!(footer.is_ascii());
        fs::write(dir2.join("daemon.trace"), "tampered\n").unwrap();
        assert!(status_line(&dir2).contains("trace=PARSE_ERROR"));
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn once_text_honours_page() {
        let dir = std::env::temp_dir().join("enxio-app-once-missing");
        let help = once_text(&dir, "help");
        assert!(help.contains("ENXIO-SERVER - help & about"));
        assert!(help.contains("Jump : O overview | F fleet | A audit | H help"));
        let audit = once_text(&dir, "audit");
        assert!(audit.contains("ENXIO-SERVER - audit view"));
        assert!(audit.contains("no spec.json"));
        let fleet = once_text(&dir, "fleet");
        assert!(fleet.contains("ENXIO-SERVER - fleet view"));
        assert!(fleet.contains("no spec.json"));
        let overview = once_text(&dir, "overview");
        assert!(overview.contains("Exodus Router"));
        assert!(!overview.contains("help & about"));
    }

    #[test]
    fn fleet_view_reads_spec_and_inventory() {
        let dir = std::env::temp_dir().join(format!("enxio-app-fleet-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("spec.json"), include_str!("../../../examples/spec-small.json")).unwrap();
        fs::write(
            dir.join("inventory.json"),
            include_str!("../../../examples/router-inventory.json"),
        )
        .unwrap();
        let lines = fleet_lines(&dir);
        let text = lines.join("\n");
        assert!(text.contains("ENXIO-SERVER - fleet view"));
        assert!(text.contains("claim=SIMULATION"));
        assert!(text.contains("ports    : rdp-ingress:ingress:3389/tcp"));
        assert!(text.contains("inventory: 2 nodes (active=1 idle=1 retired=0)"));
        assert!(text.contains("attest   : "));
        assert!(text.contains("node     : eu-1 active [europe,pool-a]"));
        assert!(text.contains("reality  : SIMULATION"));
        assert!(lines.iter().all(|l| l.is_ascii()));
        let empty = fleet_lines(&std::env::temp_dir().join("enxio-app-fleet-missing-dir"));
        assert!(empty.iter().any(|l| l.contains("no spec.json")));
        assert!(empty.iter().any(|l| l.contains("no inventory.json")));
        assert!(page_lines(&dir, "fleet") == lines);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn audit_view_matches_cli_hash() {
        let dir = std::env::temp_dir().join(format!("enxio-app-audit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("spec.json"), include_str!("../../../examples/spec-100tb.json")).unwrap();
        fs::write(
            dir.join("inventory.json"),
            include_str!("../../../examples/router-inventory.json"),
        )
        .unwrap();
        let no_trace = audit_lines(&dir);
        let text = no_trace.join("\n");
        assert!(text.contains("ENXIO-SERVER - audit view"));
        assert!(text.contains("claim=SIMULATION"));
        assert!(text.contains("inventory: 2 nodes (active=1 idle=1 retired=0) opt_in=2"));
        assert!(text.contains("trace    : absent"));
        let specs = enxio_core::spec::parse_specs(&json::parse(include_str!("../../../examples/spec-100tb.json")).unwrap()).unwrap();
        let inv = enxio_router::Inventory::from_json(&json::parse(include_str!("../../../examples/router-inventory.json")).unwrap()).unwrap();
        let body = enxio_daemon::audit_body(&specs, &inv, None);
        let expect = enxio_core::sha256::sha256_hex(json::stringify(&body).as_bytes());
        assert!(text.contains(&format!("audit    : {}", expect)));
        assert!(no_trace.iter().all(|l| l.is_ascii()));
        let mut trace = ProofTrace::new();
        trace.append("tick", "1");
        trace.append("tick", "2");
        fs::write(dir.join("daemon.trace"), trace.to_text()).unwrap();
        let with_trace = audit_lines(&dir);
        let text2 = with_trace.join("\n");
        assert!(text2.contains("trace    : OK records=2 head="));
        let head = trace.head();
        let body2 = enxio_daemon::audit_body(&specs, &inv, Some((2, head)));
        let expect2 = enxio_core::sha256::sha256_hex(json::stringify(&body2).as_bytes());
        assert!(text2.contains(&format!("audit    : {}", expect2)));
        assert_ne!(expect, expect2);
        assert!(page_lines(&dir, "audit") == with_trace);
        fs::write(dir.join("daemon.trace"), "tampered\n").unwrap();
        let bad = audit_lines(&dir).join("\n");
        assert!(bad.contains("trace    : PARSE ERROR"));
        assert!(bad.contains("audit    : unavailable"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_flag() {
        assert_eq!(run_app(&["--version".to_string()]), 0);
    }

    #[test]
    fn invalid_args_are_usage_errors() {
        assert_eq!(run_app(&["--bogus".to_string()]), 2);
        assert_eq!(
            run_app(&["--gui-exit-after-ms".to_string(), "abc".to_string()]),
            2
        );
        assert_eq!(run_app(&["--gui-exit-after-ms".to_string()]), 2);
        assert_eq!(run_app(&["--state-dir".to_string()]), 2);
        assert_eq!(run_app(&["--theme".to_string(), "neon".to_string()]), 2);
        assert_eq!(run_app(&["--font-scale".to_string(), "9".to_string()]), 2);
        assert_eq!(run_app(&["--page".to_string(), "bogus".to_string()]), 2);
        assert_eq!(
            run_app(&[
                "--once".to_string(),
                "--page".to_string(),
                "fleet".to_string(),
                "--state-dir".to_string(),
                "/nonexistent-enxio-dir".to_string(),
            ]),
            0
        );
    }

    #[test]
    fn prefs_and_accessibility_helpers() {
        assert_eq!(next_theme("dark"), "light");
        assert_eq!(next_theme("light"), "dark");
        assert_eq!(cycle_font_scale(1, 1), 2);
        assert_eq!(cycle_font_scale(2, 1), 2);
        assert_eq!(cycle_font_scale(0, -1), 0);
        assert_eq!(page_for_key('o'), Some("overview"));
        assert_eq!(page_for_key('F'), Some("fleet"));
        assert_eq!(page_for_key('a'), Some("audit"));
        assert_eq!(page_for_key('A'), Some("audit"));
        assert_eq!(page_for_key('h'), Some("help"));
        assert_eq!(page_for_key('H'), Some("help"));
        assert_eq!(page_for_key('x'), None);
        for (key, ks_lo, ks_hi, vk) in [
            ('o', 0x6fu64, 0x4fu64, 0x4fusize),
            ('f', 0x66, 0x46, 0x46),
            ('a', 0x61, 0x41, 0x41),
            ('h', 0x68, 0x48, 0x48),
        ] {
            let expected = page_for_key(key);
            assert_eq!(expected, page_for_keysym(ks_lo), "x11 lower {}", key);
            assert_eq!(expected, page_for_keysym(ks_hi), "x11 upper {}", key);
            assert_eq!(expected, page_for_vk(vk), "win32 vk {}", key);
        }
        assert_eq!(page_for_keysym(0x20), None);
        assert_eq!(page_for_keysym(0x78), None);
        assert_eq!(page_for_vk(0x58), None);
        assert_eq!(next_page("overview"), "fleet");
        assert_eq!(next_page("fleet"), "audit");
        assert_eq!(next_page("audit"), "help");
        assert_eq!(next_page("help"), "overview");
        let help = help_lines();
        assert!(help.iter().any(|l| l.contains("Keys")));
        assert!(help.iter().any(|l| l.contains("Exodus Router")));
        assert!(help
            .iter()
            .filter(|l| !l.starts_with("Logs :") && !l.starts_with("Prefs:"))
            .all(|l| l.is_ascii()));
        assert!(page_lines(Path::new("/nonexistent"), "help") == help);
        assert!(page_lines(Path::new("/nonexistent"), "overview")
            .iter()
            .any(|l| l.contains("no heartbeat")));
        let saved = std::env::var("ENXIO_HOME").ok();
        let dir = std::env::temp_dir().join(format!("enxio-app-prefs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        std::env::set_var("ENXIO_HOME", &dir);
        let prefs = UiPrefs {
            theme: "light".to_string(),
            font_scale: 2,
        };
        save_prefs(&prefs);
        assert_eq!(load_prefs(), prefs);
        let opts = GuiOptions::default();
        let (theme, scale, page) = opts.resolve();
        assert_eq!(theme, "light");
        assert_eq!(scale, 2);
        assert_eq!(page, "overview");
        let _ = fs::remove_dir_all(&dir);
        match saved {
            Some(v) => std::env::set_var("ENXIO_HOME", v),
            None => std::env::remove_var("ENXIO_HOME"),
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn gui_without_display_fails_loudly() {
        let saved = std::env::var("DISPLAY").ok();
        std::env::set_var("DISPLAY", "");
        let saved_w = std::env::var("WAYLAND_DISPLAY").ok();
        std::env::set_var("WAYLAND_DISPLAY", "");
        let rc = run_app(&[
            "--gui".to_string(),
            "--gui-exit-after-ms".to_string(),
            "10".to_string(),
        ]);
        if let Some(v) = saved {
            std::env::set_var("DISPLAY", v);
        }
        if let Some(v) = saved_w {
            std::env::set_var("WAYLAND_DISPLAY", v);
        }
        assert_eq!(rc, 1);
    }
}
