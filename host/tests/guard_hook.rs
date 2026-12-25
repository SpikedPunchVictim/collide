//! `collide-guard`, the snapshot's `PreToolUse` hook program (ts-0245-bz). The process tests run the built binary with
//! a cleared environment and a temp home; none starts a daemon or reads the real home. The program must answer with
//! no daemon, no `HOME` and an empty environment.

use collide_host::guard_hook::{
    BLOCK_EXIT_CODE, guard_beside, install_panic_hook, rule_in, rule_token,
};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod common;
use common::{TempRoot, repo_root};

const GUARD: &str = env!("CARGO_BIN_EXE_collide-guard");

/// Every wait for a child has this deadline: the gates run on a loaded machine.
const DEADLINE: Duration = Duration::from_secs(20);

/// A child that is killed and reaped when the test ends, pass or fail.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Ran {
    stdout: String,
    stderr: String,
    code: Option<i32>,
    took: Duration,
}

/// Runs `program` with `args`, an empty environment (plus `env`) and `stdin`, and waits for it to end.
fn run(program: &str, args: &[&str], env: &[(&str, &Path)], stdin: &[u8]) -> Ran {
    let started = Instant::now();
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in env {
        command.env(name, value);
    }
    let mut child = Reaped(command.spawn().expect("the program should start"));
    let mut pipe = child.0.stdin.take().unwrap();
    // The program may end without reading all of a large input; a closed pipe is not the test's failure.
    let _ = pipe.write_all(stdin);
    drop(pipe);
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            started.elapsed() < DEADLINE,
            "the program did not end in {DEADLINE:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let took = started.elapsed();
    let read = |pipe: Option<&mut dyn std::io::Read>| {
        let mut text = String::new();
        pipe.map(|p| p.read_to_string(&mut text));
        text
    };
    Ran {
        stdout: read(child.0.stdout.as_mut().map(|p| p as &mut dyn std::io::Read)),
        stderr: read(child.0.stderr.as_mut().map(|p| p as &mut dyn std::io::Read)),
        code: status.code(),
        took,
    }
}

/// `collide-guard` in a temp root that is its `HOME` and its daemon root.
fn guard(stdin: &[u8]) -> Ran {
    let root = TempRoot::new();
    run(
        GUARD,
        &[],
        &[("HOME", root.path()), ("COLLIDE_DAEMON_ROOT", root.path())],
        stdin,
    )
}

fn bash(command: &str) -> Vec<u8> {
    json!({
        "session_id": "s", "transcript_path": "/x/t.jsonl", "cwd": "/x", "permission_mode": "default",
        "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_use_id": "toolu_1",
        "tool_input": {"command": command, "description": "d"},
    })
    .to_string()
    .into_bytes()
}

/// The deny's reason, after checking the deny's whole shape.
fn deny_reason(ran: &Ran) -> String {
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    let out: Value =
        serde_json::from_str(&ran.stdout).unwrap_or_else(|e| panic!("{e}: {}", ran.stdout));
    assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "deny");
    out["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap()
        .to_string()
}

fn assert_allowed(ran: &Ran) {
    assert_eq!(ran.code, Some(0), "{}", ran.stderr);
    assert_eq!(ran.stdout, "");
}

#[test]
fn a_git_push_is_denied_with_the_message_and_exit_zero() {
    let reason = deny_reason(&guard(&bash("git push origin task")));
    assert!(
        reason.starts_with("`git push` is not allowed in Collide runs."),
        "{reason}"
    );
    assert!(
        reason.contains("Commit locally; Collide merges your branch"),
        "{reason}"
    );
}

#[test]
fn the_denial_ends_with_the_token_of_its_entry() {
    let reason = deny_reason(&guard(&bash("git -C . push")));
    assert!(reason.ends_with("[collide-rule: git push]"), "{reason}");
    assert_eq!(rule_in(&reason), Some("git push"));
}

#[test]
fn a_denial_through_a_wrapper_names_the_entry_too() {
    let reason = deny_reason(&guard(&bash("bash -c 'gh pr create --fill'")));
    assert_eq!(rule_in(&reason), Some("gh * create"));
}

#[test]
fn the_token_reads_back_as_it_was_written() {
    for rule in ["git push", "git branch -D", "gh * create", "hook-input"] {
        let message = format!("Some text. {}", rule_token(rule));
        assert_eq!(rule_in(&message), Some(rule));
    }
}

#[test]
fn a_message_without_a_token_has_no_rule() {
    assert_eq!(rule_in("`git push` is not allowed"), None);
    assert_eq!(rule_in(""), None);
}

#[test]
fn a_commit_that_mentions_push_is_allowed_with_no_output() {
    assert_allowed(&guard(&bash(r#"git commit -m "fix push""#)));
}

#[test]
fn a_non_bash_tool_is_allowed_with_no_output() {
    let input = json!({"tool_name": "Read", "tool_input": {"file_path": "/x/y"}}).to_string();
    assert_allowed(&guard(input.as_bytes()));
}

#[test]
fn another_tool_is_not_looked_at_even_when_its_input_holds_a_listed_command() {
    let input =
        json!({"tool_name": "Write", "tool_input": {"command": "git push", "content": "git push"}});
    assert_allowed(&guard(input.to_string().as_bytes()));
}

#[test]
fn the_other_fields_of_the_hook_input_are_ignored() {
    let input = json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "future_field": {"a": [1, 2]}});
    assert_allowed(&guard(input.to_string().as_bytes()));
}

fn assert_refused_with(input: &[u8], rule: &str) {
    let reason = deny_reason(&guard(input));
    assert_eq!(rule_in(&reason), Some(rule), "{reason}");
}

#[test]
fn input_that_is_not_json_is_refused() {
    assert_refused_with(b"this is not json", "hook-input");
}

#[test]
fn empty_stdin_is_refused() {
    assert_refused_with(b"", "hook-input");
}

#[test]
fn input_that_is_not_utf8_is_refused() {
    assert_refused_with(&[0xff, 0xfe, b'{', b'}'], "hook-input");
}

#[test]
fn json_that_is_not_an_object_is_refused() {
    assert_refused_with(b"[\"Bash\"]", "hook-input");
    assert_refused_with(b"null", "hook-input");
}

#[test]
fn json_with_no_tool_name_is_refused() {
    assert_refused_with(br#"{"tool_input": {"command": "ls"}}"#, "hook-input");
    assert_refused_with(
        br#"{"tool_name": 7, "tool_input": {"command": "ls"}}"#,
        "hook-input",
    );
}

#[test]
fn a_bash_call_with_no_command_is_refused() {
    assert_refused_with(
        br#"{"tool_name": "Bash", "tool_input": {}}"#,
        "hook-no-command",
    );
    assert_refused_with(br#"{"tool_name": "Bash"}"#, "hook-no-command");
    assert_refused_with(
        br#"{"tool_name": "Bash", "tool_input": {"command": 3}}"#,
        "hook-no-command",
    );
}

#[test]
fn a_denial_comes_with_no_daemon_no_home_and_an_empty_environment_inside_the_hooks_timeout() {
    // No `HOME`, no `COLLIDE_DAEMON_ROOT`, no `PATH`: nothing to find a daemon, a socket or a config with.
    let ran = run(GUARD, &[], &[], &bash("git push"));
    assert_eq!(rule_in(&deny_reason(&ran)), Some("git push"));
    assert!(ran.took < HOOK_TIMEOUT, "took {:?}", ran.took);
}

/// The timeout `ts-0249-zx` puts on the hook entry is no shorter than this; the program takes milliseconds.
const HOOK_TIMEOUT: Duration = Duration::from_secs(10);

#[test]
fn the_program_writes_no_file_in_its_working_folder_or_home() {
    let root = TempRoot::new();
    let ran = run(
        GUARD,
        &[],
        &[("HOME", root.path()), ("COLLIDE_DAEMON_ROOT", root.path())],
        &bash("git push"),
    );
    assert_eq!(rule_in(&deny_reason(&ran)), Some("git push"));
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

const PANIC_CHILD: &str = "COLLIDE_GUARD_TEST_PANIC_CHILD";

/// The panic hook, as a unit: this test runs itself in a child process, where the marker makes it install the hook
/// and panic. The parent checks the child's exit code. The binary has no switch for a panic.
#[test]
fn a_panic_under_the_hook_ends_the_process_with_the_block_code() {
    if std::env::var_os(PANIC_CHILD).is_some() {
        install_panic_hook();
        panic!("a panic the test asked for");
    }
    let exe = std::env::current_exe().unwrap();
    let marker = Path::new("1");
    let ran = run(
        exe.to_str().unwrap(),
        &[
            "--exact",
            "a_panic_under_the_hook_ends_the_process_with_the_block_code",
            "--test-threads=1",
        ],
        &[(PANIC_CHILD, marker)],
        b"",
    );
    assert_eq!(
        ran.code,
        Some(BLOCK_EXIT_CODE),
        "{}{}",
        ran.stdout,
        ran.stderr
    );
    assert!(ran.stderr.contains("the call is refused"), "{}", ran.stderr);
    assert!(
        ran.stderr.contains("a panic the test asked for"),
        "{}",
        ran.stderr
    );
}

#[test]
fn the_guard_is_found_beside_a_binary_of_the_same_build() {
    let beside = guard_beside(Path::new("/some/target/debug/collide-daemon")).unwrap();
    assert_eq!(
        beside,
        Path::new("/some/target/debug").join(&*collide_host::os::exe_name("collide-guard"))
    );
    assert_eq!(Path::new(GUARD).file_stem().unwrap(), "collide-guard");
    assert!(guard_beside(Path::new("/")).is_none());
}

/// The hook entry of the snapshot is `{ type: command, command, timeout }`. `ts-0249-zx` has not landed, so this
/// checks the entry against the vendored schema's `hookCommand` directly. `ts-0249-zx` covers `onFailure`.
#[test]
fn the_hook_entry_shape_is_one_the_vendored_schema_accepts() {
    let path =
        repo_root().join("host/tests/adapters/claude/fixtures/claude-code-settings.schema.json");
    let schema: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let command_form = schema["$defs"]["hookCommand"]["anyOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|form| form["properties"]["type"]["const"] == "command")
        .expect("hookCommand has a command form");
    let entry = json!({"type": "command", "command": "/x/collide-guard", "timeout": 10});
    let properties = command_form["properties"].as_object().unwrap();
    for key in entry.as_object().unwrap().keys() {
        assert!(properties.contains_key(key), "the schema has no `{key}`");
    }
    for key in command_form["required"].as_array().unwrap() {
        assert!(
            entry.get(key.as_str().unwrap()).is_some(),
            "the entry lacks the required {key}"
        );
    }
    assert_eq!(properties["type"]["const"], entry["type"]);
    assert_eq!(properties["command"]["type"], "string");
    assert!(
        properties["command"]["minLength"].as_u64().unwrap()
            <= entry["command"].as_str().unwrap().len() as u64
    );
    assert_eq!(properties["timeout"]["type"], "number");
    assert!(
        entry["timeout"].as_f64().unwrap()
            > properties["timeout"]["exclusiveMinimum"].as_f64().unwrap()
    );
}
