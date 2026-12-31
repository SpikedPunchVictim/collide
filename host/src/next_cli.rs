//! `collide next` (0.11, Up next; revision 21; ts-0469-gy): manage a board's daemon-held Up next list from a terminal.
//!
//! ```text
//! collide next add <task>... [--group] [--label <name>] [--mode per_task|whole|tested] [--workflow <pack/name>] [--blocked-by <task>]... [--board <id>] [--json]
//! collide next list [--board <id>] [--json]
//! collide next move <entry-id> <position> [--board <id>] [--json]
//! collide next remove <entry-id> [--board <id>] [--json]
//! collide next resume [<entry-id>] [--board <id>] [--json]
//! collide next skip [<entry-id>] [--board <id>] [--json]
//! collide next options [--overlap on|off] [--cap <n>] [--board <id>] [--json]
//! collide next advance [--board <id>] [--json]
//! ```
//!
//! Only a person may use `collide next`: the daemon refuses agents (run agents and the Desk) with `NOT_PERMITTED`
//! (exit code 12).

use crate::call_cli::exit_of;
use crate::config_cli::open_board;
use crate::daemon::DaemonPaths;
use crate::launch::ensure_running_from_cli;
use crate::owner_client::{ClientError, OwnerClient};
use crate::task_cli::exit;
use collide_core::owner::{
    UpNextAddParams, UpNextAddedBy, UpNextAdvanceParams, UpNextEntry, UpNextEntryResult,
    UpNextGroupMode, UpNextKind, UpNextList, UpNextListParams, UpNextListResult, UpNextMoveParams,
    UpNextRemoveParams, UpNextResumeParams, UpNextSetOptionsParams, UpNextSkipParams, UpNextStatus,
};
use serde::Serialize;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(30);

pub const USAGE: &str = "\
usage: collide next add <task>... [--group] [--label <name>] [--mode per_task|whole|tested] [--workflow <pack/name>] [--blocked-by <task>]... [--board <id>] [--json]
       collide next list [--board <id>] [--json]
       collide next move <entry-id> <position> [--board <id>] [--json]
       collide next remove <entry-id> [--board <id>] [--json]
       collide next resume [<entry-id>] [--board <id>] [--json]
       collide next skip [<entry-id>] [--board <id>] [--json]
       collide next options [--overlap on|off] [--cap <n>] [--board <id>] [--json]
       collide next advance [--board <id>] [--json]";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Add {
        tasks: Vec<String>,
        kind: Option<UpNextKind>,
        label: Option<String>,
        mode: Option<UpNextGroupMode>,
        workflow: Option<String>,
        blocked_by: Vec<String>,
    },
    List,
    Move {
        id: String,
        position: u32,
    },
    Remove {
        id: String,
    },
    Resume {
        id: Option<String>,
    },
    Skip {
        id: Option<String>,
    },
    Options {
        overlap: Option<bool>,
        cap: Option<u32>,
    },
    Advance,
}

fn take_flag(words: &mut Vec<String>, flag: &str) -> bool {
    let before = words.len();
    words.retain(|w| w != flag);
    words.len() != before
}

fn take_value(words: &mut Vec<String>, flag: &str) -> Result<Option<String>, String> {
    let Some(at) = words.iter().position(|w| w == flag) else {
        return Ok(None);
    };
    if at + 1 >= words.len() {
        return Err(format!("{flag} needs a value"));
    }
    words.remove(at);
    Ok(Some(words.remove(at)))
}

fn take_values(words: &mut Vec<String>, flag: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    while let Some(v) = take_value(words, flag)? {
        out.push(v);
    }
    Ok(out)
}

fn parse_mode(raw: &str) -> Result<UpNextGroupMode, String> {
    match raw {
        "per_task" => Ok(UpNextGroupMode::PerTask),
        "whole" => Ok(UpNextGroupMode::Whole),
        "tested" => Ok(UpNextGroupMode::Tested),
        other => Err(format!(
            "unknown mode `{other}`; use per_task, whole, or tested"
        )),
    }
}

fn parse_on_off(raw: &str) -> Result<bool, String> {
    match raw {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        other => Err(format!("expected `on` or `off`, got `{other}`")),
    }
}

fn parse(args: &[String]) -> Result<(Option<String>, Asked, bool), String> {
    let mut words = args.to_vec();
    let as_json = take_flag(&mut words, "--json");
    let board = take_value(&mut words, "--board")?;
    let Some(sub) = (!words.is_empty()).then(|| words.remove(0)) else {
        return Ok((board, Asked::List, as_json));
    };
    let asked = match sub.as_str() {
        "list" => {
            check_no_unknown_flags(&words)?;
            if !words.is_empty() {
                return Err("`next list` takes no positional arguments".to_string());
            }
            Asked::List
        }
        "add" => {
            let group = take_flag(&mut words, "--group");
            let label = take_value(&mut words, "--label")?;
            let mode = take_value(&mut words, "--mode")?
                .map(|m| parse_mode(&m))
                .transpose()?;
            let workflow = take_value(&mut words, "--workflow")?;
            let blocked_by = take_values(&mut words, "--blocked-by")?;
            check_no_unknown_flags(&words)?;
            if words.is_empty() {
                return Err("name at least one task".to_string());
            }
            let kind = if group || words.len() > 1 {
                Some(UpNextKind::Group)
            } else {
                Some(UpNextKind::Task)
            };
            Asked::Add {
                tasks: words,
                kind,
                label,
                mode,
                workflow,
                blocked_by,
            }
        }
        "move" => {
            check_no_unknown_flags(&words)?;
            match words.as_slice() {
                [id, pos_raw] => {
                    let position = pos_raw.parse::<u32>().map_err(|_| {
                        format!("position `{pos_raw}` must be a non-negative integer")
                    })?;
                    Asked::Move {
                        id: id.clone(),
                        position,
                    }
                }
                _ => return Err("usage: collide next move <entry-id> <position>".to_string()),
            }
        }
        "remove" => {
            check_no_unknown_flags(&words)?;
            match words.as_slice() {
                [id] => Asked::Remove { id: id.clone() },
                _ => return Err("name one entry id to remove".to_string()),
            }
        }
        "resume" => {
            check_no_unknown_flags(&words)?;
            match words.as_slice() {
                [] => Asked::Resume { id: None },
                [id] => Asked::Resume {
                    id: Some(id.clone()),
                },
                _ => return Err("`next resume` takes at most one entry id".to_string()),
            }
        }
        "skip" => {
            check_no_unknown_flags(&words)?;
            match words.as_slice() {
                [] => Asked::Skip { id: None },
                [id] => Asked::Skip {
                    id: Some(id.clone()),
                },
                _ => return Err("`next skip` takes at most one entry id".to_string()),
            }
        }
        "options" => {
            let overlap = take_value(&mut words, "--overlap")?
                .map(|v| parse_on_off(&v))
                .transpose()?;
            let cap = take_value(&mut words, "--cap")?
                .map(|v| {
                    v.parse::<u32>()
                        .ok()
                        .filter(|n| *n >= 1)
                        .ok_or_else(|| format!("cap `{v}` must be a positive integer"))
                })
                .transpose()?;
            check_no_unknown_flags(&words)?;
            if !words.is_empty() {
                return Err("`next options` takes no positional arguments".to_string());
            }
            if overlap.is_none() && cap.is_none() {
                return Err("give --overlap on|off and/or --cap <n>".to_string());
            }
            Asked::Options { overlap, cap }
        }
        "advance" => {
            check_no_unknown_flags(&words)?;
            if !words.is_empty() {
                return Err("`next advance` takes no positional arguments".to_string());
            }
            Asked::Advance
        }
        other => {
            return Err(format!("unknown subcommand `{other}`"));
        }
    };
    Ok((board, asked, as_json))
}

fn check_no_unknown_flags(words: &[String]) -> Result<(), String> {
    if let Some(flag) = words.iter().find(|w| w.starts_with("--")) {
        return Err(format!("unknown option `{flag}`"));
    }
    Ok(())
}

pub fn run_with(
    paths: &DaemonPaths,
    args: &[String],
    cwd: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let (board_opt, asked, as_json) = match parse(args) {
        Ok(parsed) => parsed,
        Err(why) => {
            let _ = writeln!(err, "collide next: {why}\n{USAGE}");
            return exit::USAGE;
        }
    };
    if let Err(error) = ensure_running_from_cli(paths) {
        let _ = writeln!(err, "collide next: {error}");
        return exit::FAILED;
    }
    let mut client = match OwnerClient::connect(paths, "collide-cli") {
        Ok(c) => c,
        Err(error) => {
            let _ = writeln!(err, "collide next: {error}");
            return exit::FAILED;
        }
    };
    let board = match board_opt {
        Some(b) => b,
        None => match open_board(&mut client, cwd) {
            Ok(Some(b)) => b,
            Ok(None) => {
                let _ = writeln!(err, "collide next: no board for this directory; pass --board <id>");
                return exit::FAILED;
            }
            Err(why) => {
                let _ = writeln!(err, "collide next: {why}");
                return exit::FAILED;
            }
        },
    };
    let code = send(&mut client, board, asked, as_json, out, err);
    code
}

fn send(
    client: &mut OwnerClient,
    board: String,
    asked: Asked,
    as_json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match asked {
        Asked::Add {
            tasks,
            kind,
            label,
            mode,
            workflow,
            blocked_by,
        } => {
            let res: Result<UpNextEntryResult, ClientError> = client.call(
                "up_next.add",
                &UpNextAddParams {
                    board,
                    tasks,
                    kind,
                    label,
                    blocked_by,
                    mode,
                    workflow,
                },
                Some(ANSWER),
            );
            match res {
                Ok(got) => {
                    if as_json {
                        print_json(out, &got);
                    } else {
                        let _ = writeln!(out, "{}", format_entry(&got.entry));
                    }
                    exit::OK
                }
                Err(e) => report_client_error(err, e),
            }
        }
        Asked::List => {
            finish_list(client.call("up_next.list", &UpNextListParams { board }, Some(ANSWER)), as_json, out, err)
        }
        Asked::Move { id, position } => finish_list(
            client.call(
                "up_next.move",
                &UpNextMoveParams {
                    board,
                    id,
                    position,
                },
                Some(ANSWER),
            ),
            as_json,
            out,
            err,
        ),
        Asked::Remove { id } => finish_list(
            client.call(
                "up_next.remove",
                &UpNextRemoveParams { board, id },
                Some(ANSWER),
            ),
            as_json,
            out,
            err,
        ),
        Asked::Resume { id } => finish_list(
            client.call(
                "up_next.resume",
                &UpNextResumeParams { board, id },
                Some(ANSWER),
            ),
            as_json,
            out,
            err,
        ),
        Asked::Skip { id } => finish_list(
            client.call(
                "up_next.skip",
                &UpNextSkipParams { board, id },
                Some(ANSWER),
            ),
            as_json,
            out,
            err,
        ),
        Asked::Options { overlap, cap } => finish_list(
            client.call(
                "up_next.set_options",
                &UpNextSetOptionsParams {
                    board,
                    overlap,
                    cap,
                },
                Some(ANSWER),
            ),
            as_json,
            out,
            err,
        ),
        Asked::Advance => finish_list(
            client.call(
                "up_next.advance",
                &UpNextAdvanceParams { board },
                Some(ANSWER),
            ),
            as_json,
            out,
            err,
        ),
    }
}

fn finish_list(
    res: Result<UpNextListResult, ClientError>,
    as_json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match res {
        Ok(got) => {
            if as_json {
                print_json(out, &got);
            } else {
                let _ = write!(out, "{}", format_list(&got.list));
            }
            exit::OK
        }
        Err(e) => report_client_error(err, e),
    }
}

fn report_client_error(err: &mut dyn Write, error: ClientError) -> u8 {
    let code = exit_of(&error);
    match error {
        ClientError::Rpc(rpc) => {
            let _ = writeln!(err, "collide next: {}", rpc.message);
            code
        }
        other => {
            let _ = writeln!(err, "collide next: {other}");
            code
        }
    }
}

fn print_json<T: Serialize>(out: &mut dyn Write, value: &T) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        let _ = writeln!(out, "{text}");
    }
}

fn status_word(status: UpNextStatus) -> &'static str {
    match status {
        UpNextStatus::Pending => "pending",
        UpNextStatus::Running => "running",
        UpNextStatus::Landed => "landed",
        UpNextStatus::Paused => "paused",
        UpNextStatus::Skipped => "skipped",
    }
}

fn added_by_word(by: UpNextAddedBy) -> &'static str {
    match by {
        UpNextAddedBy::Person => "person",
        UpNextAddedBy::Autopilot => "autopilot",
        UpNextAddedBy::Agent => "agent",
    }
}

fn format_entry(entry: &UpNextEntry) -> String {
    let tasks = entry.tasks.join(", ");
    let kind = if entry.kind == UpNextKind::Group {
        "group"
    } else {
        "task"
    };
    let mut line = format!(
        "{}  [{}]  {}  {}  (by {})",
        entry.id,
        status_word(entry.status),
        kind,
        tasks,
        added_by_word(entry.added_by),
    );
    if let Some(reason) = &entry.pause_reason {
        line.push_str(&format!(" — {reason}"));
    } else if let Some(commit) = &entry.merge_commit {
        line.push_str(&format!(" ({})", commit.get(..7).unwrap_or(commit)));
    }
    line
}

fn format_list(list: &UpNextList) -> String {
    let mut out = String::new();
    let mode = if list.overlap { "overlap" } else { "sequential" };
    out.push_str(&format!(
        "Up next ({}, {mode}, cap {})\n",
        list.board, list.cap
    ));
    if list.paused {
        let reason = list.paused_reason.as_deref().unwrap_or("paused");
        out.push_str(&format!("PAUSED: {reason}\n"));
    }
    if list.entries.is_empty() {
        out.push_str("(empty)\n");
    } else {
        for entry in &list.entries {
            out.push_str(&format!("  {}\n", format_entry(entry)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_add_list_move_remove_and_options() {
        let (board, asked, as_json) =
            parse(&words(&["add", "t1", "--board", "b1", "--json"])).unwrap();
        assert_eq!(board.as_deref(), Some("b1"));
        assert!(as_json);
        assert_eq!(
            asked,
            Asked::Add {
                tasks: vec!["t1".into()],
                kind: Some(UpNextKind::Task),
                label: None,
                mode: None,
                workflow: None,
                blocked_by: vec![],
            }
        );

        let (_, asked, _) =
            parse(&words(&["add", "t1", "t2", "--mode", "whole"])).unwrap();
        assert!(matches!(
            asked,
            Asked::Add {
                kind: Some(UpNextKind::Group),
                mode: Some(UpNextGroupMode::Whole),
                ..
            }
        ));

        let (_, asked, _) = parse(&words(&["move", "un-2", "0"])).unwrap();
        assert_eq!(
            asked,
            Asked::Move {
                id: "un-2".into(),
                position: 0
            }
        );

        let (_, asked, _) = parse(&words(&["remove", "un-2"])).unwrap();
        assert_eq!(asked, Asked::Remove { id: "un-2".into() });

        let (_, asked, _) = parse(&words(&["options", "--overlap", "on", "--cap", "3"])).unwrap();
        assert_eq!(
            asked,
            Asked::Options {
                overlap: Some(true),
                cap: Some(3)
            }
        );
    }
}
