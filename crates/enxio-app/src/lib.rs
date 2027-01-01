//! ENXIO-APP: terminal dashboard for ENXIO-SERVER.
//!
//! Reads daemon state from `--state-dir` (heartbeat.json, daemon.trace) and
//! renders a deterministic status frame. `--once` prints one frame and exits.

use enxio_core::json::{self, Value};
use enxio_core::trace::ProofTrace;
use enxio_core::VERSION;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;

pub const APP_USAGE: &str = "\
enxio-app — ENXIO-SERVER terminal dashboard

USAGE:
  enxio-app [--state-dir <dir>] [--once]
  enxio-app --version
";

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
            Ok(_) => format!("OK records={} head={}", trace.records.len(), short(&trace.head())),
            Err(e) => format!("INVALID ({})", e),
        },
        Err(e) => format!("PARSE ERROR ({})", e),
    }
}

fn short(hash: &str) -> String {
    if hash.len() > 12 {
        format!("{}…", &hash[..12])
    } else {
        hash.to_string()
    }
}

pub fn render_frame(state_dir: &Path) -> String {
    let mut out = String::new();
    out.push_str("+--------------------------------------------------------------+\n");
    out.push_str(&format!("| {:<60} |\n", format!("ENXIO-SERVER v{}", VERSION)));
    out.push_str(&format!("| {:<60} |\n", "my vps, your vps, our vps(s)"));
    out.push_str("+--------------------------------------------------------------+\n");
    match read_heartbeat(state_dir) {
        Some(hb) => {
            let tick = hb.get("tick").and_then(|x| x.as_u64()).unwrap_or(0);
            let status = hb.get("status").and_then(|x| x.as_str()).unwrap_or("unknown");
            let inv = hb.get("inventory_hash").and_then(|x| x.as_str()).unwrap_or("absent");
            let spec = hb.get("spec_hash").and_then(|x| x.as_str()).unwrap_or("absent");
            let head = hb.get("trace_head").and_then(|x| x.as_str()).unwrap_or("-");
            out.push_str(&format!("daemon   : {} (tick {})\n", status, tick));
            out.push_str(&format!("inventory: {}\n", short(inv)));
            out.push_str(&format!("spec     : {}\n", short(spec)));
            out.push_str(&format!("trace    : {}\n", short(head)));
        }
        None => {
            out.push_str("daemon   : no heartbeat (run enxio-serverd --state-dir <dir>)\n");
        }
    }
    out.push_str(&format!("audit    : {}\n", read_trace_summary(state_dir)));
    out.push_str("vision 1 : Exodus Router — opt-in VPS inventory, manifests, capsules\n");
    out.push_str("vision 2 : Engineered VPS — virtual quotas, 100 TB target, SIMULATION\n");
    out.push_str("core     : deterministic zero-LLM, SHA-256 proof trace (CSTLR-CPM)\n");
    out.push_str("--------------------------------------------------------------\n");
    out.push_str("[r] refresh   [q] quit\n");
    out
}

pub fn run_app(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("enxio-app {}", VERSION);
        return 0;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", APP_USAGE);
        return 0;
    }
    let mut state_dir = std::path::PathBuf::from(".enxio");
    let mut once = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--state-dir" => {
                if let Some(v) = args.get(i + 1) {
                    state_dir = std::path::PathBuf::from(v);
                    i += 2;
                    continue;
                }
            }
            "--once" => once = true,
            _ => {}
        }
        i += 1;
    }
    if once || !io::stdin().is_terminal() {
        print!("{}", render_frame(&state_dir));
        let _ = io::stdout().flush();
        return 0;
    }
    let stdin = io::stdin();
    let mut reader = stdin.lock();
    loop {
        print!("{}", render_frame(&state_dir));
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
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn version_flag() {
        assert_eq!(run_app(&["--version".to_string()]), 0);
    }
}
