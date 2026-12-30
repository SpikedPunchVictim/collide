//! A person's pause (ts-0556-pz): the agent's step ends first, the run is held with nothing in the Queue, and carrying on
//! resumes the same session, also after the daemon restarted.

use super::common::{TempRoot, wait_until};
use super::fake::recording;
use super::pause::{Rig, Settings, as_a_run_agent, permission_item, value_after, written};
use collide_core::owner::code::{NOT_PERMITTED, UNAVAILABLE};
use collide_core::owner::{RpcError, RunGetResult};
use collide_core::state::{PauseCause, PhaseState, RunState};
use collide_host::file_run::PHASE_NAME;
use collide_host::owner_client::ClientError;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const HELD: RunState = RunState::Paused {
    cause: PauseCause::Person,
};

/// A recording whose tool call ends when `release` is made, and which then waits to be interrupted.
fn interrupted_after_its_step(root: &TempRoot, release: &Path) -> PathBuf {
    let mut lines: Vec<Value> = fs::read_to_string(recording("cancelled"))
        .unwrap()
        .lines()
        .filter(|line| line.starts_with('{'))
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let refused = lines
        .iter()
        .position(|line| line["say"]["message"]["content"][0]["type"] == "tool_result")
        .unwrap();
    let mut result = lines.remove(refused);
    result["say"]["message"]["content"][0]["content"] = json!("waited");
    result["say"]["message"]["content"][0]["is_error"] = json!(false);
    let interrupt = lines
        .iter()
        .position(|line| line["expect"]["type"] == "control_request")
        .unwrap();
    lines.insert(interrupt, json!({"wait_file": release}));
    lines.insert(interrupt + 1, result);
    written(root, "interrupted.jsonl", &lines)
}

/// A run in the middle of a tool call that ends when the file it gives is made.
fn working(root: &TempRoot) -> (Rig, String, PathBuf) {
    let release = root.join("release");
    let mut rig = Rig::new(
        &interrupted_after_its_step(root, &release),
        &recording("report"),
        Settings::default(),
    );
    let run = rig.started(None);
    rig.wait_running(&run);
    wait_until("the tool call runs", Duration::from_secs(30), || {
        let page: Value = rig.call("run.output", &json!({"run": run, "phase": PHASE_NAME}));
        page["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["event"]["type"] == "tool_call")
    });
    (rig, run, release)
}

/// The recorded state, which is what the app shows: the phase counts as paused a moment before its run does.
fn wait_held(rig: &mut Rig, run: &str) {
    wait_until("the run is held", Duration::from_secs(30), || {
        let got: RunGetResult = rig.call("run.get", &json!({ "run": run }));
        got.summary.state == HELD
    });
}

fn ask(rig: &mut Rig, method: &str, run: &str) {
    let _: Value = rig.call(method, &json!({ "run": run }));
}

fn refused(rig: &mut Rig, method: &str, run: &str) -> RpcError {
    let client = rig.client.as_mut().expect("a daemon runs");
    let params = json!({ "run": run });
    match client.call::<_, Value>(method, &params, Some(Duration::from_secs(60))) {
        Err(ClientError::Rpc(error)) => error,
        other => panic!("not refused: {other:?}"),
    }
}

fn carries_on_in_its_session(rig: &mut Rig, run: &str) {
    ask(rig, "run.resume", run);
    assert_eq!(rig.wait_final(run), PhaseState::Ended {});
    let launches = rig.launches();
    assert_eq!(launches.len(), 2);
    assert_eq!(
        value_after(&launches[1], "--resume"),
        value_after(&launches[0], "--session-id")
    );
}

#[test]
fn a_pause_lets_the_step_end_holds_the_run_and_carries_on_in_the_same_session() {
    let root = TempRoot::new();
    let (mut rig, run, release) = working(&root);

    ask(&mut rig, "run.pause", &run);
    assert_eq!(rig.phases.run_state(&run), Some(RunState::Running {}));
    let early = refused(&mut rig, "run.resume", &run);
    assert!(early.message.contains("still ending its step"), "{early:?}");

    fs::write(release, "").unwrap();
    wait_held(&mut rig, &run);
    assert!(
        rig.queue(&run).is_empty(),
        "it does not wait for the person"
    );
    // A second pause changes nothing.
    ask(&mut rig, "run.pause", &run);
    assert_eq!(rig.phases.run_state(&run), Some(HELD));

    carries_on_in_its_session(&mut rig, &run);
}

#[test]
fn a_held_run_is_still_held_after_a_restart_and_carries_on() {
    let root = TempRoot::new();
    let (mut rig, run, release) = working(&root);
    ask(&mut rig, "run.pause", &run);
    fs::write(release, "").unwrap();
    wait_held(&mut rig, &run);

    rig.restart();

    assert_eq!(rig.phases.run_state(&run), Some(HELD));
    carries_on_in_its_session(&mut rig, &run);
}

#[test]
fn a_pause_that_had_not_come_when_the_daemon_stopped_still_comes() {
    let root = TempRoot::new();
    let (mut rig, run, release) = working(&root);
    ask(&mut rig, "run.pause", &run);
    rig.stop_daemon();
    fs::write(release, "").unwrap();

    rig.start_daemon();

    wait_held(&mut rig, &run);
    carries_on_in_its_session(&mut rig, &run);
}

#[test]
fn a_held_run_can_be_stopped() {
    let root = TempRoot::new();
    let (mut rig, run, release) = working(&root);
    ask(&mut rig, "run.pause", &run);
    fs::write(release, "").unwrap();
    wait_held(&mut rig, &run);

    assert_eq!(rig.stop(&run).state, RunState::Stopped {});
    let record: collide_core::owner::RunRecordResult =
        rig.call("run.record", &json!({ "run": run }));
    let handoff = record
        .handoff_note_path
        .expect("stop_unstarted writes handoff.md");
    assert!(
        Path::new(&handoff).is_file(),
        "missing handoff note at {handoff}"
    );
    assert_eq!(refused(&mut rig, "run.resume", &run).code, UNAVAILABLE);
}

#[test]
fn only_a_person_pauses_or_resumes_a_run() {
    let mut rig = Rig::new(
        &recording("permission-request"),
        &recording("report"),
        Settings::default(),
    );
    let run = rig.started(None);
    permission_item(&mut rig, &run);
    let params = json!({ "run": run });
    assert_eq!(
        as_a_run_agent(
            &rig,
            &run,
            &[("run.pause", params.clone()), ("run.resume", params)]
        ),
        [json!(NOT_PERMITTED), json!(NOT_PERMITTED)]
    );
    rig.stop(&run);
}
