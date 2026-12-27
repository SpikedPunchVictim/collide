//! `collide event post` and `collide event list` (ts-0506-ev): lets the Desk (or a person) append and read board
//! events on the Events page through the running daemon.

use crate::daemon::DaemonPaths;
use crate::owner_client::OwnerClient;
use crate::task_cli::exit;
use collide_core::owner::{BoardEventWire, EventListParams, EventListResult, EventPostParams};
use std::io::Write;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

pub const USAGE: &str = "\
usage:
  collide event post --board <id> --title <text> [--body <markdown>] [--label <label>] [--icon <icon>] [--parent <id>] [--json]
  collide event list [--board <id>] [--json]";

pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let Some(sub) = args.first().map(String::as_str) else {
        let _ = writeln!(err, "collide event needs a subcommand\n{USAGE}");
        return exit::USAGE;
    };
    let rest = &args[1..];
    match sub {
        "post" => run_post(rest, out, err),
        "list" => run_list(rest, out, err),
        other => {
            let _ = writeln!(err, "collide event has no subcommand `{other}`\n{USAGE}");
            exit::USAGE
        }
    }
}

fn flag_value(args: &[String], i: &mut usize, name: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("{name} requires a value"))
}

fn connect() -> Result<OwnerClient, String> {
    let root = std::env::var(crate::daemon::ROOT_ENV).ok();
    let home = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok());
    let paths = DaemonPaths::from_env(root.as_deref(), home.as_deref())?;
    OwnerClient::connect(&paths, "collide-cli").map_err(|e| e.to_string())
}

fn run_post(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let mut board = None;
    let mut title = None;
    let mut body = None;
    let mut label = None;
    let mut icon = None;
    let mut parent_id = None;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let res = match args[i].as_str() {
            "--board" => flag_value(args, &mut i, "--board").map(|v| board = Some(v)),
            "--title" => flag_value(args, &mut i, "--title").map(|v| title = Some(v)),
            "--body" => flag_value(args, &mut i, "--body").map(|v| body = Some(v)),
            "--label" => flag_value(args, &mut i, "--label").map(|v| label = Some(v)),
            "--icon" => flag_value(args, &mut i, "--icon").map(|v| icon = Some(v)),
            "--parent" => flag_value(args, &mut i, "--parent").map(|v| parent_id = Some(v)),
            "--json" => {
                json = true;
                Ok(())
            }
            other => Err(format!("unknown argument `{other}`")),
        };
        if let Err(msg) = res {
            let _ = writeln!(err, "collide event post: {msg}\n{USAGE}");
            return exit::USAGE;
        }
        i += 1;
    }
    let (Some(board), Some(title)) = (board, title) else {
        let _ = writeln!(err, "collide event post requires --board and --title\n{USAGE}");
        return exit::USAGE;
    };
    let mut client = match connect() {
        Ok(c) => c,
        Err(msg) => {
            let _ = writeln!(err, "collide event post: {msg}");
            return exit::FAILED;
        }
    };
    let params = EventPostParams {
        board,
        title,
        body,
        label,
        icon,
        parent_id,
    };
    match client.call::<_, BoardEventWire>("event.post", &params, Some(ANSWER)) {
        Ok(ev) => {
            if json {
                let _ = writeln!(out, "{}", serde_json::to_string(&ev).unwrap_or_default());
            } else {
                let _ = writeln!(out, "posted {}: {}", ev.id, ev.title);
            }
            exit::OK
        }
        Err(e) => {
            let _ = writeln!(err, "collide event post: {e}");
            exit::FAILED
        }
    }
}

fn run_list(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let mut board = None;
    let mut json = false;
    let mut i = 0;
    while i < args.len() {
        let res = match args[i].as_str() {
            "--board" => flag_value(args, &mut i, "--board").map(|v| board = Some(v)),
            "--json" => {
                json = true;
                Ok(())
            }
            other => Err(format!("unknown argument `{other}`")),
        };
        if let Err(msg) = res {
            let _ = writeln!(err, "collide event list: {msg}\n{USAGE}");
            return exit::USAGE;
        }
        i += 1;
    }
    let mut client = match connect() {
        Ok(c) => c,
        Err(msg) => {
            let _ = writeln!(err, "collide event list: {msg}");
            return exit::FAILED;
        }
    };
    match client.call::<_, EventListResult>("event.list", &EventListParams { board }, Some(ANSWER))
    {
        Ok(result) => {
            if json {
                let _ = writeln!(out, "{}", serde_json::to_string(&result).unwrap_or_default());
            } else {
                for ev in result.events {
                    let _ = writeln!(out, "{}  {}", ev.id, ev.title);
                }
            }
            exit::OK
        }
        Err(e) => {
            let _ = writeln!(err, "collide event list: {e}");
            exit::FAILED
        }
    }
}
