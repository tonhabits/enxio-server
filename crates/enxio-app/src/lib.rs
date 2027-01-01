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
            [--page overview|help] [--gui-exit-after-ms <ms>]
  enxio-app --once [--state-dir <dir>]
  enxio-app --tui [--state-dir <dir>]
  enxio-app --version
  enxio-app --help

MODES:
  --gui                   native desktop window (Linux X11 / Windows Win32); default when
                          a display is available (always default on Windows)
  --once                  print one deterministic text frame and exit (CI/smoke)
  --tui                   interactive terminal dashboard ([r] refresh, [q] quit)
  --gui-exit-after-ms N   close the GUI window automatically after N ms (smoke tests)
  --theme dark|light      color theme (saved to ~/.enxio/ui.json when toggled with T)
  --font-scale 0|1|2      small / normal / large text (also +/- keys)
  --page overview|help    initial GUI view (Tab switches)

KEYS (GUI): Tab view | T theme | +/- text size | R refresh | Q / Esc quit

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

pub fn next_page(page: &str) -> String {
    if page == "overview" {
        "help".to_string()
    } else {
        "overview".to_string()
    }
}

pub fn help_lines() -> Vec<String> {
    vec![
        "ENXIO-SERVER - help & about".to_string(),
        "Keys : Tab switch view | T theme | +/- text size | R refresh | Q/Esc quit".to_string(),
        "View : overview = daemon heartbeat + audit trace + vision summaries".to_string(),
        "V1   : Exodus Router - opt-in VPS inventory, manifests, capsules".to_string(),
        "V2   : Engineered VPS - declarative capacity/OS/ports, 100 TB cap, SIMULATION".to_string(),
        "Core : deterministic zero-LLM, SHA-256 proof trace, FAKTA vs SIMULASI".to_string(),
        "Tools: enxio spec/diff/quota --json | router | capsule | trace | vm".to_string(),
        format!("Logs : {}", enxio_home().join("logs").join("enxio-app.log").display()),
        format!("Prefs: {}", prefs_path().display()),
    ]
}

pub fn page_lines(state_dir: &Path, page: &str) -> Vec<String> {
    if page == "help" {
        help_lines()
    } else {
        dashboard_lines(state_dir)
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
                    if v != "overview" && v != "help" {
                        let _ = writeln!(io::stderr(), "error: --page must be overview or help");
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
        emit(&render_frame(&state_dir));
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
    }

    #[test]
    fn prefs_and_accessibility_helpers() {
        assert_eq!(next_theme("dark"), "light");
        assert_eq!(next_theme("light"), "dark");
        assert_eq!(cycle_font_scale(1, 1), 2);
        assert_eq!(cycle_font_scale(2, 1), 2);
        assert_eq!(cycle_font_scale(0, -1), 0);
        assert_eq!(next_page("overview"), "help");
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
