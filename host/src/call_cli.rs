//! `collide call <method> [<json>]` (ts-0503-cp): asks the daemon one thing and prints its answer as JSON. It is the way
//! to every action that has no command of its own ([`crate::app_actions`]), so an agent is not held to what somebody
//! thought to make a command for.
//!
//! The daemon decides who may do what, as it does for the window. The methods that only a person answers are refused
//! here first, whoever asks. The params are the method's own, and `-` reads them from standard input.

use crate::app_actions::{self, By};
use crate::daemon::DaemonPaths;
use crate::launch::ensure_running_from_cli;
use crate::owner_client::{ClientError, OwnerClient};
use crate::task_cli::exit;
use collide_core::owner::code;
use serde_json::{Value, json};
use std::io::{Read, Write};

pub const USAGE: &str = "usage: collide call <method> [<json> | -]\n\
                         \x20      collide call --list";

/// The exit code of an error of the daemon: the same for every command that asks it one thing.
pub fn exit_of(error: &ClientError) -> u8 {
    match error {
        ClientError::Rpc(error) => match error.code {
            code::INVALID_PARAMS | code::METHOD_NOT_FOUND => exit::USAGE,
            code::NOT_FOUND => exit::ID,
            code::CONFLICT => exit::CONFLICT,
            code::NOT_PERMITTED => exit::REFUSED,
            _ => exit::FAILED,
        },
        _ => exit::FAILED,
    }
}

/// Every method `collide call` takes, one on a line.
fn list() -> String {
    app_actions::ACTIONS
        .iter()
        .filter(|(_, by)| matches!(by, By::Call | By::Command(_)))
        .map(|(method, by)| match by {
            By::Command(name) => format!("{method}  (or: collide {name})\n"),
            _ => format!("{method}\n"),
        })
        .collect()
}

/// Reads the arguments after `call`. The error is the exit code and the message.
fn parse(args: &[String], input: &mut dyn Read) -> Result<(String, Value), (u8, String)> {
    let usage = |message: String| (exit::USAGE, format!("{message}\n{USAGE}"));
    let (method, given) = match args {
        [method] => (method, None),
        [method, params] => (method, Some(params)),
        _ => {
            return Err(usage(
                "name one method, and its params as one JSON object".into(),
            ));
        }
    };
    match app_actions::find(method) {
        Some(By::Command(_) | By::Call) => {}
        Some(By::Person(why)) => {
            return Err((
                exit::REFUSED,
                format!("{method} is a person's to do: {why}"),
            ));
        }
        Some(By::Window(why)) => {
            return Err((
                exit::REFUSED,
                format!("{method} is not for a command: {why}"),
            ));
        }
        None => {
            return Err(usage(format!(
                "no method `{method}`; `collide call --list` lists them"
            )));
        }
    }
    let text = match given.map(String::as_str) {
        None => return Ok((method.clone(), json!({}))),
        Some("-") => {
            let mut text = String::new();
            input
                .read_to_string(&mut text)
                .map_err(|e| (exit::FAILED, format!("cannot read standard input: {e}")))?;
            text
        }
        Some(text) => text.to_string(),
    };
    match serde_json::from_str(&text) {
        Ok(params @ Value::Object(_)) => Ok((method.clone(), params)),
        Ok(_) => Err(usage("the params are not a JSON object".into())),
        Err(error) => Err(usage(format!("the params are not JSON: {error}"))),
    }
}

/// Runs the command against the daemon at `paths`. `args` are the arguments after `call`.
pub fn run_with(
    paths: &DaemonPaths,
    args: &[String],
    input: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    if args == ["--list"] {
        let _ = write!(out, "{}", list());
        return exit::OK;
    }
    let (method, params) = match parse(args, input) {
        Ok(parsed) => parsed,
        Err((code, message)) => {
            let _ = writeln!(err, "collide call: {message}");
            return code;
        }
    };
    if let Err(message) = ensure_running_from_cli(paths) {
        let _ = writeln!(
            err,
            "collide call: the daemon is not running and did not start: {message}"
        );
        return exit::FAILED;
    }
    let answer: Result<Value, ClientError> = OwnerClient::connect(paths, "collide call")
        .and_then(|mut client| client.call(&method, &params, None));
    match answer {
        Ok(answer) => {
            let _ = writeln!(out, "{answer:#}");
            exit::OK
        }
        Err(error) => {
            let _ = writeln!(err, "collide call {method}: {error}");
            exit_of(&error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(words: &[&str], input: &str) -> Result<(String, Value), u8> {
        let args: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        parse(&args, &mut input.as_bytes()).map_err(|(code, _)| code)
    }

    #[test]
    fn params_come_from_the_line_or_from_standard_input() {
        let want = Ok(("run.calls".to_string(), json!({"run": "r"})));
        assert_eq!(parsed(&["run.calls", r#"{"run":"r"}"#], ""), want);
        assert_eq!(parsed(&["run.calls", "-"], r#"{"run":"r"}"#), want);
        assert_eq!(
            parsed(&["ask.usage"], ""),
            Ok(("ask.usage".to_string(), json!({})))
        );
    }

    #[test]
    fn what_only_a_person_answers_is_refused_before_the_daemon_is_asked() {
        for method in [
            "queue.answer",
            "run.revoke_host",
            "ui_tools.token",
            "run.terminal_input",
        ] {
            assert_eq!(parsed(&[method, "{}"], ""), Err(exit::REFUSED), "{method}");
            assert!(!list().contains(method), "{method}");
        }
    }

    #[test]
    fn a_window_method_is_refused_before_the_daemon_is_asked() {
        let args = vec!["shell.save_file".to_string(), "{}".to_string()];
        let (code, message) = parse(&args, &mut "".as_bytes()).unwrap_err();
        assert_eq!(code, exit::REFUSED);
        assert!(
            message.starts_with("shell.save_file is not for a command: "),
            "{message}"
        );
        assert!(!list().contains("shell.save_file"));
    }

    #[test]
    fn a_wrong_line_is_refused() {
        for words in [
            &[][..],
            &["no.method"],
            &["run.get", "[]"],
            &["run.get", "{"],
            &["run.get", "{}", "x"],
        ] {
            assert_eq!(parsed(words, ""), Err(exit::USAGE), "{words:?}");
        }
    }
}
