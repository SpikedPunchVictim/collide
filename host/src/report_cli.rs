//! `collide report span|metric|progress` (0.5, Reporting; Stage 7): lets shell scripts inside a hook's process tree
//! append structured report lines to `$COLLIDE_REPORT` without speaking JSON by hand.
//!
//! Outside Collide (`COLLIDE_REPORT` unset or empty), `collide report` does nothing and says so on stderr (or still
//! runs the wrapped command for `span ... -- <cmd>`).

use crate::task_cli::exit;
use collide_core::report::REPORT_VERSION;
use serde_json::{Map, Value, json};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Environment variable naming the shared report JSONL file inherited by hook subprocesses.
pub const REPORT_VAR: &str = "COLLIDE_REPORT";

/// Environment variable naming the hook's own non-inherited primary report JSONL file (R5).
pub const REPORT_OWN_VAR: &str = "COLLIDE_REPORT_OWN";

/// Environment variable carrying the active parent span id for nested `collide report span` calls.
pub const REPORT_PARENT_VAR: &str = "COLLIDE_REPORT_PARENT";

pub const USAGE: &str = "\
usage:
  collide report span <name> [--attr key=value ...] -- <command> [args...]
  collide report metric <name> <value> [--unit <unit>]
  collide report progress <done> [total]";

static SPAN_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_span_id() -> String {
    let pid = std::process::id();
    let seq = SPAN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{pid}-{seq}")
}

/// Formats the current wall time as ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SS.mmmZ`).
pub fn utc_now_iso8601() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = dur.as_secs();
    let millis = dur.subsec_millis();
    let days = (total_secs / 86_400) as i64;
    let sod = total_secs % 86_400;
    let hour = sod / 3600;
    let minute = (sod % 3600) / 60;
    let second = sod % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01 -> (Y, M, D)).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn append_line(path: &Path, value: &Value) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("could not open report file `{}`: {e}", path.display()))?;
    let line = serde_json::to_string(value).map_err(|e| format!("encoding report line: {e}"))?;
    writeln!(file, "{line}")
        .map_err(|e| format!("could not write report file `{}`: {e}", path.display()))
}

fn active_report_path() -> Option<String> {
    std::env::var(REPORT_VAR).ok().filter(|v| !v.is_empty())
}

/// Entry point for `collide report <subcommand> ...`.
pub fn run(args: &[String], stderr: &mut dyn Write) -> u8 {
    let Some((sub, rest)) = args.split_first() else {
        let _ = writeln!(stderr, "{USAGE}");
        return exit::USAGE;
    };
    match sub.as_str() {
        "span" => run_span(rest, stderr),
        "metric" => run_metric(rest, stderr),
        "progress" => run_progress(rest, stderr),
        "-h" | "--help" | "help" => {
            let _ = writeln!(stderr, "{USAGE}");
            exit::OK
        }
        other => {
            let _ = writeln!(
                stderr,
                "collide report: unknown subcommand `{other}`\n{USAGE}"
            );
            exit::USAGE
        }
    }
}

fn run_span(args: &[String], stderr: &mut dyn Write) -> u8 {
    let Some(sep) = args.iter().position(|a| a == "--") else {
        let _ = writeln!(
            stderr,
            "collide report span: missing `-- <command>`\n{USAGE}"
        );
        return exit::USAGE;
    };
    let head = &args[..sep];
    let cmd_args = &args[sep + 1..];
    if head.is_empty() || cmd_args.is_empty() {
        let _ = writeln!(
            stderr,
            "collide report span: needs <name> and <command>\n{USAGE}"
        );
        return exit::USAGE;
    }
    let name = &head[0];
    let mut attrs = Map::new();
    let mut i = 1;
    while i < head.len() {
        if head[i] == "--attr" {
            let Some(pair) = head.get(i + 1) else {
                let _ = writeln!(stderr, "collide report span: --attr needs key=value");
                return exit::USAGE;
            };
            let Some((k, v)) = pair.split_once('=') else {
                let _ = writeln!(
                    stderr,
                    "collide report span: --attr `{pair}` must be key=value"
                );
                return exit::USAGE;
            };
            attrs.insert(k.to_string(), Value::String(v.to_string()));
            i += 2;
        } else {
            let _ = writeln!(
                stderr,
                "collide report span: unexpected argument `{}`",
                head[i]
            );
            return exit::USAGE;
        }
    }

    let report_path = active_report_path();
    let id = next_span_id();
    let parent = std::env::var(REPORT_PARENT_VAR)
        .ok()
        .filter(|v| !v.is_empty());

    if let Some(ref path) = report_path {
        let mut start = json!({
            "v": REPORT_VERSION,
            "kind": "span.start",
            "t": utc_now_iso8601(),
            "id": id,
            "name": name,
        });
        if let Some(ref p) = parent {
            start["parent"] = Value::String(p.clone());
        }
        if !attrs.is_empty() {
            start["attrs"] = Value::Object(attrs);
        }
        if let Err(error) = append_line(Path::new(path), &start) {
            let _ = writeln!(stderr, "collide report: {error}");
        }
    } else {
        let _ = writeln!(
            stderr,
            "collide report: COLLIDE_REPORT is not set (outside Collide); running command without recording"
        );
    }

    let mut command = Command::new(&cmd_args[0]);
    command.args(&cmd_args[1..]);
    if report_path.is_some() {
        command.env(REPORT_PARENT_VAR, &id);
    }
    let status = match command.status() {
        Ok(status) => status,
        Err(error) => {
            if let Some(ref path) = report_path {
                let end = json!({
                    "v": REPORT_VERSION,
                    "kind": "span.end",
                    "t": utc_now_iso8601(),
                    "id": id,
                    "status": "error",
                });
                let _ = append_line(Path::new(path), &end);
            }
            let _ = writeln!(
                stderr,
                "collide report span: could not run `{}`: {error}",
                cmd_args[0]
            );
            return exit::FAILED;
        }
    };

    if let Some(ref path) = report_path {
        let end = json!({
            "v": REPORT_VERSION,
            "kind": "span.end",
            "t": utc_now_iso8601(),
            "id": id,
            "status": if status.success() { "ok" } else { "error" },
        });
        if let Err(error) = append_line(Path::new(path), &end) {
            let _ = writeln!(stderr, "collide report: {error}");
        }
    }

    status
        .code()
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(if status.success() { 0 } else { 1 })
}

fn run_metric(args: &[String], stderr: &mut dyn Write) -> u8 {
    if args.len() < 2 {
        let _ = writeln!(
            stderr,
            "collide report metric: needs <name> <value>\n{USAGE}"
        );
        return exit::USAGE;
    }
    let name = &args[0];
    let Ok(value) = args[1].parse::<f64>() else {
        let _ = writeln!(
            stderr,
            "collide report metric: `{}` is not a number",
            args[1]
        );
        return exit::USAGE;
    };
    let mut unit: Option<String> = None;
    let mut i = 2;
    while i < args.len() {
        if args[i] == "--unit" {
            let Some(u) = args.get(i + 1) else {
                let _ = writeln!(stderr, "collide report metric: --unit needs a value");
                return exit::USAGE;
            };
            unit = Some(u.clone());
            i += 2;
        } else {
            let _ = writeln!(
                stderr,
                "collide report metric: unexpected argument `{}`",
                args[i]
            );
            return exit::USAGE;
        }
    }

    let Some(path) = active_report_path() else {
        let _ = writeln!(
            stderr,
            "collide report: COLLIDE_REPORT is not set (outside Collide); nothing written"
        );
        return exit::OK;
    };
    let mut line = json!({
        "v": REPORT_VERSION,
        "kind": "metric",
        "t": utc_now_iso8601(),
        "name": name,
        "value": value,
    });
    if let Some(u) = unit {
        line["unit"] = Value::String(u);
    }
    if let Err(error) = append_line(Path::new(&path), &line) {
        let _ = writeln!(stderr, "collide report: {error}");
        return exit::FAILED;
    }
    exit::OK
}

fn run_progress(args: &[String], stderr: &mut dyn Write) -> u8 {
    if args.is_empty() || args.len() > 2 {
        let _ = writeln!(
            stderr,
            "collide report progress: needs <done> [total]\n{USAGE}"
        );
        return exit::USAGE;
    }
    let Ok(done) = args[0].parse::<u64>() else {
        let _ = writeln!(
            stderr,
            "collide report progress: `{}` is not a count",
            args[0]
        );
        return exit::USAGE;
    };
    let total = if let Some(raw) = args.get(1) {
        match raw.parse::<u64>() {
            Ok(n) => Some(n),
            Err(_) => {
                let _ = writeln!(stderr, "collide report progress: `{raw}` is not a count");
                return exit::USAGE;
            }
        }
    } else {
        None
    };

    let Some(path) = active_report_path() else {
        let _ = writeln!(
            stderr,
            "collide report: COLLIDE_REPORT is not set (outside Collide); nothing written"
        );
        return exit::OK;
    };
    let mut line = json!({
        "v": REPORT_VERSION,
        "kind": "progress",
        "t": utc_now_iso8601(),
        "done": done,
    });
    if let Some(t) = total {
        line["total"] = Value::from(t);
    }
    if let Err(error) = append_line(Path::new(&path), &line) {
        let _ = writeln!(stderr, "collide report: {error}");
        return exit::FAILED;
    }
    exit::OK
}
