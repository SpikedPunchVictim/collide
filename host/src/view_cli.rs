//! `collide view` (ts-0503-cp): reads and changes what the Collide window shows, through the window's own tools (0.2, The
//! UI-tools endpoint).
//!
//! The endpoint wants a token. This command takes it from `COLLIDE_UI_TOKEN` and looks nowhere else: it does not open
//! the keychain, so an agent has the window only when somebody gave it the token. A run's agent is refused, because a
//! run gets no window (0.9). The port is the one the app keeps in the settings, `ui_tools.port`.

use crate::auth::RUN_MARKER;
use crate::daemon::DaemonPaths;
use crate::launch::ensure_running_from_cli;
use crate::owner_client::{ClientError, OwnerClient};
use crate::task_cli::exit;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::time::Duration;

pub const USAGE: &str = "usage: collide view --list\n\
                         \x20      collide view <tool> [<json>]";

/// The variable that holds the endpoint's token.
pub const TOKEN_ENV: &str = "COLLIDE_UI_TOKEN";

/// Longer than the endpoint's own wait for the window, which is 10 s.
const WAIT: Duration = Duration::from_secs(15);

/// The most that is read of an answer, in bytes.
const MAX_ANSWER: u64 = 16 * 1024 * 1024;

type Failed = (u8, String);

/// The JSON-RPC message for the arguments after `view`.
fn message(args: &[String]) -> Result<Value, Failed> {
    let usage = |message: String| (exit::USAGE, format!("{message}\n{USAGE}"));
    let (method, params) = match args {
        [list] if list == "--list" => ("tools/list", json!({})),
        [tool] => ("tools/call", json!({"name": tool, "arguments": {}})),
        [tool, given] => {
            let arguments: Value = serde_json::from_str(given)
                .map_err(|error| usage(format!("the arguments are not JSON: {error}")))?;
            ("tools/call", json!({"name": tool, "arguments": arguments}))
        }
        _ => return Err(usage("name one tool of the window".to_string())),
    };
    Ok(json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
}

/// Sends `message` to the endpoint at `port` and gives the result of its answer.
fn ask(port: u16, token: &str, message: &Value) -> Result<Value, Failed> {
    let lost = |error: std::io::Error| {
        (
            exit::FAILED,
            format!("the Collide window did not answer ({error}); is the app open?"),
        )
    };
    let body = message.to_string();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).map_err(lost)?;
    stream.set_read_timeout(Some(WAIT)).map_err(lost)?;
    stream
        .write_all(
            format!(
                "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n\
                 Content-Type: application/json\r\nAccept: application/json\r\n\
                 Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .as_bytes(),
        )
        .map_err(lost)?;
    let mut text = String::new();
    stream
        .take(MAX_ANSWER)
        .read_to_string(&mut text)
        .map_err(lost)?;
    let answer: Value = text
        .split_once("\r\n\r\n")
        .and_then(|(_, body)| serde_json::from_str(body).ok())
        .ok_or((exit::FAILED, "the window's answer was not readable".into()))?;
    match answer.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err((
            exit::REFUSED,
            answer["error"]["message"]
                .as_str()
                .unwrap_or("the window refused")
                .to_string(),
        )),
    }
}

fn port_of(paths: &DaemonPaths) -> Result<u16, Failed> {
    ensure_running_from_cli(paths).map_err(|message| {
        (
            exit::FAILED,
            format!("the daemon is not running and did not start: {message}"),
        )
    })?;
    let got: Result<Value, ClientError> = OwnerClient::connect(paths, "collide view")
        .and_then(|mut client| client.call("config.get", &json!({"key": "ui_tools.port"}), None));
    let got = got.map_err(|error| (exit::FAILED, error.to_string()))?;
    got["value"]
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .ok_or((
            exit::FAILED,
            "the Collide app has not opened its window's tools yet; open the app".into(),
        ))
}

/// Runs the command. `args` are the arguments after `view`, and `env` reads the environment.
pub fn run_with(
    paths: &DaemonPaths,
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let answer = message(args).and_then(|message| {
        if env(RUN_MARKER).is_some() {
            return Err((
                exit::REFUSED,
                "a run's agent has no window; use `collide tasks` and `collide runs`".into(),
            ));
        }
        // A token with a line break in it would write a header of its own.
        let token = env(TOKEN_ENV)
            .filter(|token| !token.is_empty() && token.chars().all(|c| c.is_ascii_graphic()))
            .ok_or((
                exit::REFUSED,
                format!("set {TOKEN_ENV} to the token the Agents page of Collide shows"),
            ))?;
        ask(port_of(paths)?, &token, &message)
    });
    match answer {
        Ok(result) => {
            let _ = writeln!(out, "{result:#}");
            // A tool that failed says so in its result, in words for the agent.
            if result["isError"] == json!(true) {
                exit::REFUSED
            } else {
                exit::OK
            }
        }
        Err((code, message)) => {
            let _ = writeln!(err, "collide view: {message}");
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::path::Path;
    use std::thread;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    /// Asks a server that answers `body`; gives what came back and the request it read.
    fn asked(body: &'static str) -> (Result<Value, Failed>, String) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut read = Vec::new();
            let mut buffer = [0; 4096];
            while !String::from_utf8_lossy(&read).contains("\"tools/call\"") {
                let n = stream.read(&mut buffer).unwrap();
                read.extend_from_slice(&buffer[..n]);
            }
            write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{body}").unwrap();
            String::from_utf8(read).unwrap()
        });
        let message = message(&args(&["query", r#"{"subject":"tasks"}"#])).unwrap();
        let got = ask(port, "tok", &message);
        (got, server.join().unwrap())
    }

    #[test]
    fn a_tool_is_called_with_its_arguments_and_the_token() {
        let (got, request) = asked(r#"{"jsonrpc":"2.0","id":1,"result":{"content":[]}}"#);
        assert_eq!(got, Ok(json!({"content": []})));
        assert!(
            request.contains("Authorization: Bearer tok\r\n"),
            "{request}"
        );
        assert!(request.contains(r#""subject":"tasks""#), "{request}");
    }

    #[test]
    fn a_refusal_of_the_endpoint_is_told_in_its_words() {
        let (got, _) = asked(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32001,"message":"no"}}"#);
        assert_eq!(got, Err((exit::REFUSED, "no".to_string())));
    }

    #[test]
    fn with_no_token_a_bad_one_or_inside_a_run_nothing_is_asked() {
        let paths = DaemonPaths::under(Path::new("/nonexistent"));
        let said = |run: Option<&str>, token: Option<&str>| {
            let env = |name: &str| match name {
                RUN_MARKER => run.map(str::to_string),
                _ => token.map(str::to_string),
            };
            run_with(
                &paths,
                &args(&["query"]),
                &env,
                &mut Vec::new(),
                &mut Vec::new(),
            )
        };
        assert_eq!(said(None, None), exit::REFUSED);
        assert_eq!(said(None, Some("a\r\nX: b")), exit::REFUSED);
        assert_eq!(said(Some("run-1"), Some("tok")), exit::REFUSED);
    }
}
