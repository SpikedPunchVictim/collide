//! An ACP agent as the ask agent, through the daemon (ts-0208-dx): the daemon picks the adapter by the entry's kind,
//! runs the fake ACP child under a shim with the ask profile, and answers what the child asks. A child is a script in
//! the rig's `bin/` that runs `fake_acp.py` on a recording of the ACP tests; it is named for the command the entry
//! gives (`opencode` for the one that must get the permission configuration). Each test has the rig of `ask_run`: a
//! daemon of its own under a temp root that is also its home, a `MemorySecretStore`, and an `env_clear()`ed world.
//!
//! The fake window is a thread that listens on 127.0.0.1 and answers a `tools/call` with a result, so the call the
//! child makes from what `session/new` carried reaches something that checks the header.

use super::common::{PYTHON, wait_until, write_executable};
use super::{PATIENCE, Rig, TOKEN, files_holding, start_params};
use collide_core::agent::{AgentEvent, ToolKind};
use collide_core::ask::AskEnd;
use collide_host::adapters::acp::ask::{ACP_ASK_PROMPT, OPENCODE_CONFIG, OPENCODE_CONFIG_VAR};
use collide_host::listeners::{Listener, ListenerCheck};
use collide_host::secret_store::{Secret, SecretStore};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

fn acp_fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/adapters/acp/fixtures")
}

/// The entries: one ACP agent, `acp`, that runs `command` with `acp --x`, and what `extra` adds to the entry.
pub(super) fn entries(command: &str, extra: &str) -> String {
    let extra: String = extra.lines().map(|line| format!("    {line}\n")).collect();
    format!(
        "agents:\n  acp:\n    kind: acp\n    command: {command}\n    args: [acp, \"--x\"]\n    \
         read: [$FOLDER]\n{extra}"
    )
}

/// The child `name` in the rig's `bin/`: `fake_acp.py` playing `recording`.
pub(super) fn write_child(rig: &Rig, name: &str, recording: &str) {
    let script = acp_fixtures().join("fake_acp.py");
    let recording = acp_fixtures().join(format!("recordings/{recording}.jsonl"));
    write_executable(
        &rig.root.join(&format!("bin/{name}")),
        &format!(
            "#!/bin/sh\nexec {PYTHON} '{}' '{}' \"$@\"\n",
            script.display(),
            recording.display()
        ),
    );
}

/// A listener check that finds `found` for every pid and notes the pids it was asked about.
fn fake_listeners(found: Vec<Listener>) -> (ListenerCheck, Arc<Mutex<Vec<u32>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let check = ListenerCheck {
        source: Arc::new(move |pid| {
            seen.lock().unwrap().push(pid);
            Ok(found.clone())
        }),
        first_after: Duration::ZERO,
    };
    (check, asked)
}

fn listener(address: &str, port: u16) -> Listener {
    Listener {
        address: address.into(),
        port,
    }
}

/// A rig whose entry `acp` runs the child `command` playing `recording`, with a fake listener check that finds
/// nothing.
pub(super) fn rig_for(recording: &str, command: &str, extra: &str) -> Rig {
    rig_with(recording, command, extra, fake_listeners(Vec::new()).0)
}

fn rig_with(recording: &str, command: &str, extra: &str, listeners: ListenerCheck) -> Rig {
    let name = Path::new(command)
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let rig = Rig::build_with("ask-finish", &entries(command, extra), true, |options| {
        options.listener_check = listeners;
    });
    write_child(&rig, &name, recording);
    rig
}

fn json_in(path: &Path) -> Value {
    wait_until("the child wrote the file", PATIENCE, || path.is_file());
    serde_json::from_str(&fs::read_to_string(path).unwrap()).expect("the file is JSON")
}

/// What the child saw when it started: its words, its environment and its working folder.
fn launch_of(rig: &Rig) -> Value {
    json_in(&rig.folder.join("launch.json"))
}

fn env_of(launch: &Value) -> BTreeMap<String, String> {
    launch["env"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, value)| (name.clone(), value.as_str().unwrap().to_string()))
        .collect()
}

/// What the child's wrapper script sees when it is started with exactly `env` in `cwd`: the script is run by `sh` and
/// then python, as the child is, so what they add on their own (`PWD`, and on macOS the interpreter's variables) is in
/// it. A variable the daemon added or left out shows as a difference from the environment the child saw.
fn child_sees(env: &BTreeMap<String, String>, cwd: &Path) -> BTreeMap<String, String> {
    let script = format!(
        "exec '{}' -c 'import os, json; print(json.dumps(dict(os.environ)))'",
        super::common::python()
    );
    let output = Command::new(super::common::SH)
        .args(["-c", &script])
        .env_clear()
        .envs(env)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .expect("sh starts");
    serde_json::from_slice(&output.stdout).expect("python printed the environment")
}

/// Checks that the agent saw `env` and what any child of the shell sees, and nothing else.
fn assert_sees(seen: &BTreeMap<String, String>, env: &BTreeMap<String, String>, cwd: &Path) {
    if cfg!(windows) {
        // The launcher and the shell of Windows add names of their own, and change the form of `PATH`. What must not
        // be there is something of the daemon's, which is this test's process.
        for (name, value) in env.iter().filter(|(name, _)| *name != "PATH") {
            assert_eq!(seen.get(name), Some(value), "{name}");
        }
        let own = |name: &&String| name.starts_with("CARGO") || name.starts_with("NEXTEST");
        assert_eq!(seen.keys().find(own), None);
        return;
    }
    assert_eq!(*seen, child_sees(env, cwd));
}

// ---- the run -----------------------------------------------------------------------------------------------------

#[test]
fn the_daemon_runs_an_acp_entry_as_the_ask_agent_and_its_events_and_outcome_reach_the_connection() {
    let rig = rig_for("ask-acp-finish", "fake-agent", "");
    let mut stream = rig.start(rig.id(), "acp", "group the ready tasks");
    let notice = stream.outcome();
    assert_eq!(notice.outcome.end, AskEnd::Finished {});
    assert!(
        stream.messages().iter().any(|text| text.contains("Done.")),
        "{:?}",
        stream.messages()
    );
    assert!(
        stream
            .events()
            .iter()
            .any(|event| matches!(event.event, AgentEvent::TurnEnd { .. }))
    );
    let prompt = json_in(&rig.folder.join("prompt.json"));
    assert_eq!(
        prompt["params"]["prompt"][0]["text"],
        format!("{ACP_ASK_PROMPT}\n\nThe request:\ngroup the ready tasks"),
        "the first prompt is the fixed ask prompt, then the request as the person typed it"
    );
    // The composed prompt is in the child's journal and nowhere Collide keeps for the person: the record and the
    // events say what the ask did, and the request is not in them as a prompt.
    let record = fs::read_to_string(rig.ask_dir(rig.id()).join("record.json")).unwrap();
    assert!(!record.contains(ACP_ASK_PROMPT), "the record");
    assert!(!record.contains("The request:"), "the record");
    assert!(
        !format!("{:?}", stream.seen).contains(ACP_ASK_PROMPT),
        "the events"
    );
    rig.assert_child_gone();
}

#[test]
fn an_acp_read_tool_call_is_an_event_of_kind_read_which_is_what_clears_the_no_files_were_read_flag()
{
    let rig = rig_for("ask-acp-finish", "fake-agent", "");
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(stream.end(), AskEnd::Finished {});
    let reads: Vec<_> = stream
        .events()
        .into_iter()
        .filter_map(|notice| match notice.event {
            AgentEvent::ToolCall { kind, tool, .. } => Some((kind, tool)),
            _ => None,
        })
        .collect();
    assert_eq!(
        reads,
        vec![(ToolKind::Read, Some("Read notes.txt".to_string()))]
    );
}

#[test]
fn a_cancel_ends_an_acp_ask_cancelled_and_the_child_is_gone() {
    let rig = rig_for("ask-acp-hold", "fake-agent", "");
    let mut stream = rig.start(rig.id(), "acp", "go");
    stream.wait_message("Working.");
    let mut other = rig.client();
    let _: collide_core::owner::Ack = other
        .call(
            "ask.cancel",
            &json!({ "ask": rig.id() }),
            Some(Duration::from_secs(60)),
        )
        .expect("the cancel is answered");
    assert_eq!(stream.outcome().outcome.end, AskEnd::Cancelled {});
    rig.assert_child_gone();
}

#[test]
fn collides_timeout_ends_an_acp_ask_timed_out_and_the_child_is_gone() {
    let rig = rig_for("ask-acp-hold", "fake-agent", "timeout_s: 5");
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(
        stream.outcome().outcome.end,
        AskEnd::TimedOut { after_s: 5 }
    );
    rig.assert_child_gone();
}

#[test]
fn an_agent_with_no_http_mcp_support_ends_the_ask_failed_in_plain_text_before_session_new() {
    let rig = rig_for("ask-acp-no-http", "fake-agent", "");
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(
        stream.outcome().outcome.end,
        AskEnd::Failed {
            text: "this agent cannot use HTTP MCP servers (`acp`: the agent says no)".to_string()
        }
    );
    assert!(
        !rig.folder.join("session-new.json").exists(),
        "the child never saw a session/new"
    );
    rig.assert_child_gone();
}

#[test]
fn an_agent_that_fails_its_handshake_ends_the_ask_failed_and_does_not_hold_until_the_timeout() {
    let rig = rig_for("ask-acp-handshake-error", "fake-agent", "");
    let mut stream = rig.start(rig.id(), "acp", "go");
    match stream.outcome().outcome.end {
        AskEnd::Failed { text } => assert!(text.starts_with("agent error: "), "{text}"),
        other => panic!("expected a failure, got {other:?}"),
    }
    rig.assert_child_gone();
}

#[test]
fn an_agent_that_exits_with_no_response_ends_the_ask_failed_or_lost_and_never_finished() {
    let rig = rig_for("ask-acp-crash", "fake-agent", "");
    let mut stream = rig.start(rig.id(), "acp", "go");
    let end = stream.outcome().outcome.end;
    assert!(
        matches!(end, AskEnd::Failed { .. } | AskEnd::Lost {}),
        "{end:?}"
    );
}

#[test]
fn a_command_that_is_not_on_the_path_ends_the_ask_failed_and_starts_nothing() {
    let rig = Rig::build_with("ask-finish", &entries("nowhere-agent", ""), true, |_| {});
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(
        stream.outcome().outcome.end,
        AskEnd::Failed {
            text: "`nowhere-agent` was not found on PATH".to_string()
        }
    );
    assert!(rig.phases.state(&Rig::key(rig.id())).is_none());
}

// ---- the endpoint ------------------------------------------------------------------------------------------------

/// One call the window got: the `Authorization` header and the JSON-RPC body.
pub(super) type Call = (Option<String>, Value);

/// The window: answers a `tools/call` of the endpoint with a result, and keeps what it was sent.
pub(super) struct FakeWindow {
    pub(super) url: String,
    seen: Arc<Mutex<Vec<Call>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeWindow {
    pub(super) fn start() -> FakeWindow {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback socket");
        listener.set_nonblocking(true).unwrap();
        let url = format!(
            "http://127.0.0.1:{}/mcp",
            listener.local_addr().unwrap().port()
        );
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (kept, stopped) = (seen.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => answer(stream, &kept),
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        FakeWindow {
            url,
            seen,
            stop,
            thread: Some(thread),
        }
    }

    pub(super) fn calls(&self) -> Vec<Call> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for FakeWindow {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn answer(mut stream: TcpStream, kept: &Mutex<Vec<Call>>) {
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 1024];
    let (head, mut body) = loop {
        let Ok(read) = stream.read(&mut chunk) else {
            return;
        };
        if read == 0 {
            return;
        }
        bytes.extend_from_slice(&chunk[..read]);
        if let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break (
                String::from_utf8_lossy(&bytes[..at]).to_string(),
                bytes[at + 4..].to_vec(),
            );
        }
    };
    let header = |name: &str| {
        head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name)
                .then(|| value.trim().to_string())
        })
    };
    let length: usize = header("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    while body.len() < length {
        let Ok(read) = stream.read(&mut chunk) else {
            return;
        };
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    let request: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    kept.lock()
        .unwrap()
        .push((header("authorization"), request.clone()));
    let reply = json!({
        "jsonrpc": "2.0", "id": request["id"],
        "result": { "content": [{ "type": "text", "text": "12 rows" }], "isError": false }
    })
    .to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
}

#[test]
fn the_endpoint_call_the_child_makes_from_session_new_reaches_the_window_with_the_ask_token() {
    let rig = rig_for("ask-acp-call", "fake-agent", "");
    let window = FakeWindow::start();
    let mut stream = rig.start_with_params(&json!({
        "ask": rig.id(), "board": rig.board, "agent": "acp", "request": "go",
        "endpoint": window.url, "token": TOKEN
    }));
    assert_eq!(stream.end(), AskEnd::Finished {});
    let calls = window.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(
        calls[0].0.as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert_eq!(calls[0].1["method"], "tools/call");
    assert_eq!(calls[0].1["params"]["name"], "query");
    let new = json_in(&rig.folder.join("session-new.json"));
    assert_eq!(
        new["params"]["mcpServers"],
        json!([{
            "type": "http", "name": "collide", "url": window.url,
            "headers": [{ "name": "Authorization", "value": format!("Bearer {TOKEN}") }]
        }])
    );
    assert_eq!(
        new["params"]["cwd"],
        rig.folder.display().to_string(),
        "session/new's folder is the first readable folder"
    );
}

#[test]
fn the_token_is_in_no_argv_log_record_event_or_environment_and_in_the_journal_of_the_phase_only() {
    let rig = rig_for("ask-acp-call", "fake-agent", "");
    let window = FakeWindow::start();
    let mut stream = rig.start_with_params(&json!({
        "ask": rig.id(), "board": rig.board, "agent": "acp", "request": "go",
        "endpoint": window.url, "token": TOKEN
    }));
    assert_eq!(stream.end(), AskEnd::Finished {});
    let launch = launch_of(&rig);
    assert!(!launch["argv"].to_string().contains(TOKEN), "argv");
    assert!(!launch["env"].to_string().contains(TOKEN), "environment");
    assert!(!rig.log.text().contains(TOKEN), "the daemon's log");
    assert!(
        !format!("{:?}", stream.seen).contains(TOKEN),
        "an event or the outcome"
    );
    assert!(
        !fs::read_to_string(rig.ask_dir(rig.id()).join("record.json"))
            .unwrap()
            .contains(TOKEN),
        "the record"
    );
    assert!(
        files_holding(&rig.ask_dir(rig.id()), TOKEN).is_empty(),
        "the ask folder"
    );
    let holding = files_holding(&rig.root.join("data"), TOKEN);
    let journal = rig
        .root
        .join(&format!("data/runs/{}/ask/journal", rig.id()));
    assert_eq!(
        holding,
        vec![journal],
        "session/new is journaled before the child reads it, so the phase's journal holds the token"
    );
}

// ---- the environment ---------------------------------------------------------------------------------------------

#[test]
fn the_child_gets_path_home_the_env_lines_the_secrets_the_run_markers_and_git_signed_out_and_nothing_else()
 {
    let rig = rig_for(
        "ask-acp-finish",
        "fake-agent",
        "env: { A: \"1\", B: \"two=2\" }\nsecrets: { SEEDED_KEY: my-item }",
    );
    let value = "seeded-value-7f3a91c2d85e4b06";
    rig.secrets.set("my-item", &Secret::new(value)).unwrap();
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(stream.end(), AskEnd::Finished {});
    let launch = launch_of(&rig);
    let seen = env_of(&launch);
    let started = seen
        .get("COLLIDE_RUN_START")
        .expect("the run's start time is a marker");
    let expected = BTreeMap::from([
        (
            "PATH".to_string(),
            format!("{}/bin:/usr/bin:/bin", rig.root.path().display()),
        ),
        ("HOME".to_string(), rig.root.path().display().to_string()),
        ("A".to_string(), "1".to_string()),
        ("B".to_string(), "two=2".to_string()),
        ("SEEDED_KEY".to_string(), value.to_string()),
        ("COLLIDE_RUN".to_string(), rig.id().to_string()),
        ("COLLIDE_RUN_START".to_string(), started.clone()),
        ("GIT_CONFIG_COUNT".to_string(), "1".to_string()),
        (
            "GIT_CONFIG_KEY_0".to_string(),
            "credential.helper".to_string(),
        ),
        ("GIT_CONFIG_VALUE_0".to_string(), String::new()),
    ]);
    assert_sees(&seen, &expected, &rig.folder);
    assert!(!seen.contains_key(OPENCODE_CONFIG_VAR));
    assert_eq!(launch["argv"], json!(["acp", "--x"]));
    assert_eq!(launch["cwd"], rig.folder.display().to_string());
    assert!(
        files_holding(&rig.root.join("data"), value).is_empty(),
        "the secret is in no file the daemon wrote"
    );
    assert!(!rig.log.text().contains(value), "the daemon's log");
}

#[test]
fn for_opencode_the_child_gets_path_home_the_env_lines_the_secrets_and_the_permission_configuration_and_nothing_else()
 {
    let rig = rig_for("ask-acp-finish", "opencode", "env: { A: \"1\" }");
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(stream.end(), AskEnd::Finished {});
    let seen = env_of(&launch_of(&rig));
    let started = seen
        .get("COLLIDE_RUN_START")
        .expect("the run's start time is a marker");
    let expected = BTreeMap::from([
        (
            "PATH".to_string(),
            format!("{}/bin:/usr/bin:/bin", rig.root.path().display()),
        ),
        ("HOME".to_string(), rig.root.path().display().to_string()),
        ("A".to_string(), "1".to_string()),
        (OPENCODE_CONFIG_VAR.to_string(), OPENCODE_CONFIG.to_string()),
        ("COLLIDE_RUN".to_string(), rig.id().to_string()),
        ("COLLIDE_RUN_START".to_string(), started.clone()),
        ("GIT_CONFIG_COUNT".to_string(), "1".to_string()),
        (
            "GIT_CONFIG_KEY_0".to_string(),
            "credential.helper".to_string(),
        ),
        ("GIT_CONFIG_VALUE_0".to_string(), String::new()),
    ]);
    assert_sees(&seen, &expected, &rig.folder);
}

#[test]
fn an_opencode_entry_whose_env_replaces_the_permission_configuration_is_refused_at_the_ask() {
    let rig = rig_for(
        "ask-acp-finish",
        "opencode",
        &format!("env: {{ {OPENCODE_CONFIG_VAR}: \"{{}}\" }}"),
    );
    let mut stream = rig.start(rig.id(), "acp", "go");
    match stream.outcome().outcome.end {
        AskEnd::Failed { text } => assert!(text.contains(OPENCODE_CONFIG_VAR), "{text}"),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert!(
        rig.phases.state(&Rig::key(rig.id())).is_none(),
        "nothing started"
    );
}

#[test]
fn a_flag_the_settings_refuse_refuses_the_ask_naming_it() {
    for flag in ["--mdns", "--cors"] {
        let yaml = format!(
            "agents:\n  acp:\n    kind: acp\n    command: fake-agent\n    args: [acp, \"{flag}\"]\n    \
             read: [$FOLDER]\n"
        );
        let rig = Rig::build_with("ask-finish", &yaml, true, |_| {});
        let error = rig.refusal(start_params(&rig, rig.id(), "acp"));
        assert!(error.message.contains(flag), "{}", error.message);
        assert!(rig.phases.state(&Rig::key(rig.id())).is_none());
    }
}

// ---- what the agent asks -----------------------------------------------------------------------------------------

#[test]
fn a_read_inside_the_readable_folder_is_allowed_and_a_command_is_refused_over_the_wire() {
    let rig = rig_for("ask-acp-permission", "fake-agent", "");
    fs::write(rig.folder.join("notes.txt"), "notes").unwrap();
    let mut stream = rig.start(rig.id(), "acp", "go");
    // The child exits 97 when a reply is not the one the recording expects (`once`, then `reject`).
    assert_eq!(stream.end(), AskEnd::Finished {});
    let asked = stream
        .events()
        .into_iter()
        .filter(|notice| matches!(notice.event, AgentEvent::PermissionRequest { .. }))
        .count();
    assert_eq!(asked, 2);
}

// ---- the listener check ------------------------------------------------------------------------------------------

#[test]
fn the_listener_check_runs_after_the_start_and_at_the_end_by_the_childs_pid_and_the_record_keeps_the_port()
 {
    let (check, asked) = fake_listeners(vec![listener("127.0.0.1", 4096)]);
    let rig = rig_with("ask-acp-finish", "opencode", "", check);
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(stream.end(), AskEnd::Finished {});
    let pid = rig.child_pid();
    let asked = asked.lock().unwrap().clone();
    #[cfg(unix)]
    assert_eq!(asked, vec![pid, pid]);
    // On Windows the child is the launcher of the script, whose python has a pid of its own.
    #[cfg(windows)]
    assert!(asked.len() == 2 && asked[0] == asked[1], "{asked:?} {pid}");
    let found = json!([{ "address": "127.0.0.1", "port": 4096 }]);
    assert_eq!(
        rig.record(rig.id())["listeners"],
        json!({
            "checks": [
                { "when": "after_start", "found": found, "problem": null },
                { "when": "at_end", "found": found, "problem": null }
            ],
            "found": found
        })
    );
}

#[test]
fn a_cancelled_ask_is_checked_at_its_end_too() {
    let (check, asked) = fake_listeners(vec![listener("127.0.0.1", 4096)]);
    let rig = rig_with("ask-acp-hold", "fake-agent", "", check);
    let mut stream = rig.start(rig.id(), "acp", "go");
    stream.wait_message("Working.");
    let mut other = rig.client();
    let _: collide_core::owner::Ack = other
        .call(
            "ask.cancel",
            &json!({ "ask": rig.id() }),
            Some(Duration::from_secs(60)),
        )
        .unwrap();
    assert_eq!(stream.outcome().outcome.end, AskEnd::Cancelled {});
    assert!(asked.lock().unwrap().len() >= 2);
    let record = rig.record(rig.id());
    let whens: Vec<&str> = record["listeners"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["when"].as_str().unwrap())
        .collect();
    assert_eq!(whens, ["after_start", "at_end"]);
}

#[test]
fn a_listener_check_that_fails_is_a_problem_in_the_record_and_does_not_end_the_ask() {
    let check = ListenerCheck {
        source: Arc::new(|_| Err("lsof stand-in failed".to_string())),
        first_after: Duration::ZERO,
    };
    let rig = rig_with("ask-acp-finish", "fake-agent", "", check);
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(stream.end(), AskEnd::Finished {});
    let record = rig.record(rig.id());
    assert_eq!(record["listeners"]["found"], json!([]));
    for check in record["listeners"]["checks"].as_array().unwrap() {
        assert_eq!(check["problem"], "lsof stand-in failed", "{check}");
        assert_eq!(check["found"], json!([]));
    }
}

#[test]
fn an_agent_that_ended_before_the_end_check_says_so_and_is_not_reported_as_listening_on_nothing() {
    let (check, _) = fake_listeners(Vec::new());
    let rig = rig_with("ask-acp-crash", "fake-agent", "", check);
    let mut stream = rig.start(rig.id(), "acp", "go");
    let _ = stream.outcome();
    let record = rig.record(rig.id());
    let checks = record["listeners"]["checks"].as_array().unwrap();
    let end = checks
        .iter()
        .find(|check| check["when"] == "at_end")
        .unwrap();
    assert!(
        end["problem"]
            .as_str()
            .is_some_and(|text| text.contains("ended")),
        "{end}"
    );
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the script launcher is between the daemon and the program that listens"
)]
fn the_real_lsof_reports_the_port_the_child_opened_in_the_record() {
    let mut system = ListenerCheck::system();
    system.first_after = Duration::ZERO;
    let rig = rig_with("ask-acp-listen", "fake-agent", "", system);
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(stream.end(), AskEnd::Finished {});
    let port: u16 = fs::read_to_string(rig.folder.join("port.txt"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let record = rig.record(rig.id());
    assert_eq!(
        record["listeners"]["found"],
        json!([{ "address": "127.0.0.1", "port": port }])
    );
}

#[test]
fn the_real_lsof_reports_no_port_for_a_child_that_opened_none() {
    let mut system = ListenerCheck::system();
    system.first_after = Duration::ZERO;
    let rig = rig_with("ask-acp-finish", "fake-agent", "", system);
    let mut stream = rig.start(rig.id(), "acp", "go");
    assert_eq!(stream.end(), AskEnd::Finished {});
    let record = rig.record(rig.id());
    assert_eq!(record["listeners"]["found"], json!([]));
    for check in record["listeners"]["checks"].as_array().unwrap() {
        assert_eq!(check["problem"], Value::Null, "{check}");
    }
}
