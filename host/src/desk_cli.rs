//! `collide desk` (ts-0498-hb): how the Desk reads what the Collide window shows, and focuses its Tasks page on some
//! tasks. The daemon holds both and judges the caller by its process, so no window token is handed out.

use crate::daemon::DaemonPaths;
use crate::launch::ensure_running_from_cli;
use crate::owner_client::OwnerClient;
use crate::task_cli::exit;
use collide_core::owner::{
    Ack, DeskFocus, DeskFocusEntry, DeskFocusParams, DeskScreenParams, DeskScreenResult,
};
use std::io::Write;
use std::time::Duration;

const ANSWER: Duration = Duration::from_secs(15);

/// The variable that names the Desk's board in its own session.
pub const BOARD_ENV: &str = "COLLIDE_DESK_BOARD";

pub const USAGE: &str = "\
usage:
  collide desk screen
  collide desk focus <label> <json list of {\"key\": ..., \"reason\": ...}>
  collide desk focus --whole-board
  (--board <id> before the arguments names a board other than the Desk's)";

/// What the arguments after `desk` ask for.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Screen,
    Focus(DeskFocus),
}

fn parse(args: &[String]) -> Result<Asked, String> {
    match args {
        [word] if word == "screen" => Ok(Asked::Screen),
        [word, flag] if word == "focus" && flag == "--whole-board" => Ok(Asked::Focus(DeskFocus {
            label: String::new(),
            entries: Vec::new(),
        })),
        [word, label, list] if word == "focus" => {
            let entries: Vec<DeskFocusEntry> = serde_json::from_str(list)
                .map_err(|error| format!("the tasks are not such a JSON list: {error}"))?;
            if entries.is_empty() {
                return Err("name at least one task, or use --whole-board".to_string());
            }
            Ok(Asked::Focus(DeskFocus {
                label: label.clone(),
                entries,
            }))
        }
        _ => Err("name `screen` or `focus`".to_string()),
    }
}

pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let (board, rest) = match args {
        [flag, id, rest @ ..] if flag == "--board" => (Some(id.clone()), rest),
        _ => (std::env::var(BOARD_ENV).ok(), args),
    };
    let asked = match parse(rest) {
        Ok(asked) => asked,
        Err(why) => {
            let _ = writeln!(err, "collide desk: {why}\n{USAGE}");
            return exit::USAGE;
        }
    };
    let Some(board) = board else {
        let _ = writeln!(err, "collide desk: name the board with --board\n{USAGE}");
        return exit::USAGE;
    };
    match send(board, asked) {
        Ok(said) => {
            let _ = writeln!(out, "{said}");
            exit::OK
        }
        Err(why) => {
            let _ = writeln!(err, "collide desk: {why}");
            exit::FAILED
        }
    }
}

fn send(board: String, asked: Asked) -> Result<String, String> {
    let root = std::env::var(crate::daemon::ROOT_ENV).ok();
    let home = std::env::var("HOME").ok();
    let paths = DaemonPaths::from_env(root.as_deref(), home.as_deref())?;
    ensure_running_from_cli(&paths).map_err(|error| error.to_string())?;
    let mut client =
        OwnerClient::connect(&paths, "collide-cli").map_err(|error| error.to_string())?;
    match asked {
        Asked::Screen => {
            let got: DeskScreenResult = client
                .call("desk.screen", &DeskScreenParams { board }, Some(ANSWER))
                .map_err(|error| error.to_string())?;
            Ok(match got.screen {
                Some(screen) => serde_json::to_string(&screen).map_err(|e| e.to_string())?,
                None => "nothing on screen is shared".to_string(),
            })
        }
        Asked::Focus(focus) => {
            let _: Ack = client
                .call(
                    "desk.focus",
                    &DeskFocusParams { board, focus },
                    Some(ANSWER),
                )
                .map_err(|error| error.to_string())?;
            Ok("sent to the window; the person can change or undo it".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(given: &[&str]) -> Vec<String> {
        given.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn a_focus_names_its_tasks_and_why() {
        let asked = parse(&words(&[
            "focus",
            "Desk",
            r#"[{"key":"plan:a","reason":"why"}]"#,
        ]));
        let Ok(Asked::Focus(focus)) = asked else {
            panic!("not a focus: {asked:?}")
        };
        assert_eq!(focus.entries[0].reason, "why");
    }

    #[test]
    fn an_empty_focus_is_only_the_whole_board() {
        assert!(parse(&words(&["focus", "Desk", "[]"])).is_err());
        assert!(parse(&words(&["focus", "--whole-board"])).is_ok());
    }
}
