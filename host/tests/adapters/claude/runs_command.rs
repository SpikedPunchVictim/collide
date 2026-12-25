//! `collide runs`, `start`, `queue` and `call` (ts-0503-cp): the real binary, against a daemon in this process with fake
//! Claude, as a person's terminal and as a run's agent (`COLLIDE_RUN` in its environment, as a run has it). The binary
//! gets a cleared environment whose home and daemon root are the test's own.

use super::common::TempRoot;
use super::fake::recording;
use super::file_run::{Fixture, Setup};
use super::quick_run::{create, open, quick, run_get, started, wait_ended, wait_item, write_file};
use collide_core::owner::QueueKind;
use collide_host::auth::RUN_MARKER;
use collide_host::task_cli::exit;
use serde_json::{Value, json};
use std::process::{Command, Stdio};

struct Said {
    code: u8,
    out: String,
    err: String,
}

impl Said {
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|e| panic!("{e}: {}{}", self.out, self.err))
    }
}

/// `collide <words>` in the fixture's repository, from inside the run `agent_of` when it is given.
fn collide(fx: &Fixture, agent_of: Option<&str>, words: &[&str]) -> Said {
    let output = Command::new(env!("CARGO_BIN_EXE_collide"))
        .args(words)
        .current_dir(&fx.repo)
        .env_clear()
        .env("PATH", super::common::SYSTEM_PATH)
        .env("HOME", fx.root.path())
        .env("COLLIDE_DAEMON_ROOT", fx.root.path())
        .envs(agent_of.map(|run| (RUN_MARKER, run)))
        .stdin(Stdio::null())
        .output()
        .expect("collide runs");
    Said {
        code: output.status.code().expect("an exit code") as u8,
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

/// A run whose agent asked for a permission and waits.
fn waiting() -> (Fixture, String) {
    let mut fx = Fixture::new(&recording("permission-request"), Setup::default());
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, "Add a greeting");
    let run = started(&mut fx, &board, &key);
    wait_item(&mut fx, &run, QueueKind::Permission);
    (fx, run)
}

#[test]
fn a_run_that_is_over_is_listed_and_read_back() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("made.txt", "ok\n")]);
    let run = started(&mut fx, &board, &key);
    wait_ended(&mut fx, &run);

    let listed = collide(&fx, None, &["runs", "--json"]);
    assert_eq!(listed.json()["runs"][0]["id"], json!(run), "{}", listed.err);
    assert_eq!(
        collide(&fx, None, &["runs", "--live", "--json"]).json()["runs"],
        json!([])
    );
    let shown = collide(&fx, None, &["runs", &run]);
    assert!(shown.out.contains(&key), "{}{}", shown.out, shown.err);
    let diff = collide(&fx, None, &["runs", &run, "diff"]);
    assert!(diff.out.contains("made.txt"), "{}{}", diff.out, diff.err);
    let patch = collide(&fx, None, &["runs", &run, "diff", "made.txt"]);
    assert!(patch.out.contains("ok"), "{}{}", patch.out, patch.err);
    let output = collide(&fx, None, &["runs", &run, "output", "--json"]).json();
    assert!(!output.as_array().unwrap().is_empty());
    assert_eq!(collide(&fx, None, &["runs", &run, "wait"]).code, exit::OK);
}

#[test]
fn wait_ends_when_the_run_needs_a_person_and_says_what_for() {
    let (fx, run) = waiting();
    let said = collide(&fx, None, &["runs", &run, "wait", "--json"]);
    assert_eq!(said.code, exit::WAITING, "{}", said.err);
    assert_eq!(said.json()["queue"][0]["kind"], json!("permission"));
}

#[test]
fn a_run_that_goes_on_says_when_its_agent_last_wrote_and_one_that_is_over_does_not() {
    let (mut fx, run) = waiting();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let wrote = run_get(&mut fx, &run).summary.last_output_ms;
    assert!(
        wrote.is_some_and(|at| at <= now && now - at < 120_000),
        "{wrote:?} at {now}"
    );

    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("made.txt", "ok\n")]);
    let run = started(&mut fx, &board, &key);
    wait_ended(&mut fx, &run);
    assert_eq!(run_get(&mut fx, &run).summary.last_output_ms, None);
}

#[test]
fn several_tasks_are_started_with_one_command() {
    let root = TempRoot::new();
    let (mut fx, board, first) = quick(&root, &[write_file("made.txt", "ok\n")]);
    let second = create(&mut fx, &board, "Another");
    let said = collide(&fx, None, &["start", &first, &second, "--json"]);
    assert_eq!(said.code, exit::OK, "{}", said.err);
    let runs = said.json();
    assert_eq!(
        [&runs[0]["task"], &runs[1]["task"]],
        [&json!(first), &json!(second)]
    );
    for run in runs.as_array().unwrap() {
        wait_ended(&mut fx, run["run"].as_str().unwrap());
    }
}

#[test]
fn a_task_is_named_without_its_source_too() {
    let root = TempRoot::new();
    let (mut fx, board, first) = quick(&root, &[write_file("made.txt", "ok\n")]);
    let second = create(&mut fx, &board, "Another");
    let bare = |key: &str| key.split_once(':').unwrap().1.to_string();
    let said = collide(
        &fx,
        None,
        &["start", &bare(&first), &bare(&second), "--json"],
    );
    assert_eq!(said.code, exit::OK, "{}", said.err);
    let runs = said.json();
    assert_eq!(
        [&runs[0]["task"], &runs[1]["task"]],
        [&json!(first), &json!(second)]
    );
    for run in runs.as_array().unwrap() {
        wait_ended(&mut fx, run["run"].as_str().unwrap());
    }
}

#[test]
fn a_task_that_is_not_there_starts_none_of_them() {
    let root = TempRoot::new();
    let (fx, _, key) = quick(&root, &[]);
    let said = collide(&fx, None, &["start", &key, "scratch:sc-9999-zz"]);
    assert_eq!(said.code, exit::ID, "{}", said.err);
    assert_eq!(
        collide(&fx, None, &["runs", "--json"]).json()["runs"],
        json!([])
    );
}

#[test]
fn call_reaches_an_action_with_no_command_of_its_own() {
    let (fx, run) = waiting();
    let said = collide(
        &fx,
        None,
        &["call", "run.record", &json!({"run": run}).to_string()],
    );
    assert_eq!(said.code, exit::OK, "{}", said.err);
    assert!(said.json().is_object());
    let missing = collide(&fx, None, &["call", "run.get", r#"{"run":"run-0"}"#]);
    assert_eq!(missing.code, exit::ID, "{}", missing.err);
}

#[test]
fn a_runs_agent_reads_runs_and_starts_and_answers_nothing() {
    let (mut fx, run) = waiting();
    let agent = Some(run.as_str());
    for words in [
        &["runs", "--json"][..],
        &["runs", &run],
        &["queue", "--json"],
        &["queue", &run],
    ] {
        let said = collide(&fx, agent, words);
        assert_eq!(said.code, exit::OK, "{words:?}: {}", said.err);
    }
    let repo = fx.repo.clone();
    let board = open(&mut fx, &repo);
    let key = create(&mut fx, &board, "Another");
    let start = collide(&fx, agent, &["start", &key]);
    assert_eq!(start.code, exit::REFUSED, "{}", start.err);
    let params = json!({"board": board, "tasks": [key]}).to_string();
    let call = collide(&fx, agent, &["call", "run.start", &params]);
    assert_eq!(call.code, exit::REFUSED, "{}", call.err);
    let item = fx.queue(&run)[0].id.clone();
    let reply = json!({"item": item, "answer": {"kind": "permission", "reply": {"kind": "allow"}}});
    for who in [agent, None] {
        let said = collide(&fx, who, &["call", "queue.answer", &reply.to_string()]);
        assert_eq!(said.code, exit::REFUSED, "{}", said.err);
    }
    assert_eq!(fx.queue(&run).len(), 1, "the request still waits");
}
