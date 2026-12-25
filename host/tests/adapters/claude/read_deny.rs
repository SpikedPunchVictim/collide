//! A file tool's request for a path the run may not read, through the daemon (ts-0265-kd; 0.3, How a Claude run is
//! guarded; Stage 3e): the daemon answers it itself with a deny, as it answers a request when no person is present
//! (`presence.rs`), and nothing asks. A path the run keeps, and a path under no row, ask as they always did. Fake
//! Claude plays the request; each test has a daemon of its own under a temp root, its data folder and home are in that
//! root, git reads no configuration and nothing here reads the owner's files.

use super::common::TempRoot;
use super::file_run::{Fixture, Setup};
use super::host_allows::stream_named;
use super::quick_run::{quick_in, start, start_params, wait_item};
use collide_core::change::ActorKind;
use collide_core::events::{
    Event, EventBody, GuardLayer, GuardScope, GuardVerdict, PermissionAnswer,
};
use collide_core::guard_mode::GuardMode;
use collide_core::owner::{QueueKind, RunStartResult};
use collide_core::state::RunState;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

/// What the agent is told for a Read.
const READ_REFUSAL: &str = "Read was refused. Rule: that path is outside what this run may read or change, and no \
     person is asked about it. Instead: work with the files of your worktree, and do not try another way to reach \
     that path.";

/// The same for an Edit.
const EDIT_REFUSAL: &str = "Edit was refused. Rule: that path is outside what this run may read or change, and no \
     person is asked about it. Instead: work with the files of your worktree, and do not try another way to reach \
     that path.";

/// The other run's token file, which the tests make under the data folder before the daemon's run starts.
const OTHER_TOKEN: &str = "runs/other-run/token";

/// Another project's transcript, which the tests make under the home.
const OTHER_TRANSCRIPT: &str = ".claude/projects/-work-other-project/session.jsonl";

// ---- the stream --------------------------------------------------------------------------------------------------

/// A fixture with a board and a task, a stream not yet written, and the files the tests name: the other run's token
/// below the data folder and another project's transcript below the home.
struct Rig {
    fx: Fixture,
    board: String,
    key: String,
    /// Holds the stream; it lives as long as the test.
    recording: TempRoot,
}

impl Rig {
    fn new() -> Rig {
        let recording = TempRoot::new();
        let stream = recording.join(STREAM);
        let (fx, board, key) = quick_in(Fixture::new(&stream, Setup::default()));
        let token = fx.root.join("data").join(OTHER_TOKEN);
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        fs::write(&token, "another run's token\n").unwrap();
        let transcript = fx.root.join("home").join(OTHER_TRANSCRIPT);
        fs::create_dir_all(transcript.parent().unwrap()).unwrap();
        fs::write(&transcript, "{\"text\":\"another project\"}\n").unwrap();
        Rig {
            fx,
            board,
            key,
            recording,
        }
    }

    /// The stream in which the agent asks to use `tool` on `input`, and the fake waits for `expected` as the answer
    /// when there is one. `before` are steps of the fake that run first (a link in the worktree). It is written
    /// here, after the daemon's paths are known, and the fake reads it when the phase starts.
    fn asks(&self, tool: &str, input: &Value, expected: Option<Value>, before: &[Value]) {
        let mut steps: Vec<Value> = before.to_vec();
        steps.push(
            json!({"say": {"type": "control_request", "request_id": "req-01", "request": {
            "subtype": "can_use_tool", "tool_name": tool, "display_name": tool, "input": input,
            "description": "Use the tool", "tool_use_id": "toolu_01"}}}),
        );
        if let Some(response) = expected {
            steps.push(json!({"expect": {"type": "control_response", "response": {
                "subtype": "success", "request_id": "req-01", "response": response}}}));
        }
        let written = stream_named(&self.recording, STREAM, &steps);
        assert_eq!(written, self.recording.join(STREAM));
    }

    fn start(&mut self, mode: Option<GuardMode>) -> String {
        let mut params = start_params(&self.board, &[&self.key], None);
        params.guard_mode = mode;
        match start(&mut self.fx, &params) {
            RunStartResult::Started { run } => run,
            RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
        }
    }

    /// A path below the daemon's data folder.
    fn data(&self, below: &str) -> String {
        path_text(&self.fx.root.join("data").join(below))
    }

    fn home(&self, below: &str) -> String {
        path_text(&self.fx.root.join("home").join(below))
    }
}

const STREAM: &str = "read-deny.jsonl";

/// The answer a person's allow is, as far as the fake checks it.
fn allowed() -> Option<Value> {
    Some(json!({"behavior": "allow"}))
}

fn deny(message: &str) -> Option<Value> {
    Some(json!({"behavior": "deny", "message": message}))
}

fn read(path: &str) -> Value {
    json!({"file_path": path})
}

// ---- reading the run ---------------------------------------------------------------------------------------------

fn events_of(fx: &Fixture) -> Vec<Event> {
    fx.daemon.as_ref().unwrap().events_since(0).unwrap()
}

fn permission_items(fx: &Fixture, run: &str) -> usize {
    fx.daemon
        .as_ref()
        .unwrap()
        .queue_items(Some(run))
        .iter()
        .filter(|item| item.kind == QueueKind::Permission)
        .count()
}

/// Waits for the run to end, and fails at once when a request is made a Queue item: the daemon answers a path this
/// rule holds, and nobody is there to answer it.
fn wait_denied(fx: &Fixture, run: &str) {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        assert_eq!(
            permission_items(fx, run),
            0,
            "a Queue item was made for the request"
        );
        if matches!(
            fx.phases.run_state(run),
            Some(RunState::Ended { .. } | RunState::Failed { .. })
        ) {
            return;
        }
        assert!(Instant::now() < until, "the run did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Who answered each request of `run`, and how.
fn answers(fx: &Fixture, run: &str) -> Vec<(PermissionAnswer, ActorKind)> {
    events_of(fx)
        .into_iter()
        .filter_map(|event| match event.body {
            EventBody::PermissionAnswered {
                run: of, answer, ..
            } if of == run => Some((answer, event.actor.kind)),
            _ => None,
        })
        .collect()
}

/// The `(layer, verdict, rule, scope, actor, program, host)` of each decision of `run`.
type Decided = (
    GuardLayer,
    GuardVerdict,
    Option<String>,
    GuardScope,
    ActorKind,
    Option<String>,
    Option<String>,
);

fn decisions(fx: &Fixture, run: &str) -> Vec<Decided> {
    events_of(fx)
        .into_iter()
        .filter_map(|event| match event.body {
            EventBody::GuardDecision {
                run: of,
                layer,
                verdict,
                rule,
                scope,
                actor,
                program,
                host,
                ..
            } if of == run => Some((layer, verdict, rule, scope, actor, program, host)),
            _ => None,
        })
        .collect()
}

fn read_deny_decision() -> Decided {
    (
        GuardLayer::Harness,
        GuardVerdict::Deny,
        Some("read-deny".to_string()),
        GuardScope::Once,
        ActorKind::Workflow,
        None,
        None,
    )
}

/// Checks that the run's request was denied by the daemon as this rule's own answer.
fn assert_denied(fx: &Fixture, run: &str) {
    assert_eq!(
        answers(fx, run),
        [(PermissionAnswer::Deny, ActorKind::Workflow)]
    );
    assert_eq!(decisions(fx, run), [read_deny_decision()]);
}

/// Checks that the request asked a person, as one always did, and that this rule decided nothing.
fn assert_asked(fx: &mut Fixture, run: &str) {
    wait_item(fx, run, QueueKind::Permission);
    assert!(
        decisions(fx, run).is_empty(),
        "the rule decided a request it does not hold"
    );
}

fn path_text(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

/// Plays `tool` on `input` to a daemon whose answer is the refusal `message`, and checks the daemon denied it.
fn assert_refused(mut rig: Rig, mode: Option<GuardMode>, tool: &str, input: &Value, message: &str) {
    rig.asks(tool, input, deny(message), &[]);
    let run = rig.start(mode);
    wait_denied(&rig.fx, &run);
    assert_denied(&rig.fx, &run);
}

// ---- denied ------------------------------------------------------------------------------------------------------

#[test]
fn a_read_of_another_runs_file_under_the_data_folder_is_denied_with_no_item() {
    let rig = Rig::new();
    let input = read(&rig.data(OTHER_TOKEN));
    assert_refused(rig, None, "Read", &input, READ_REFUSAL);
}

#[test]
fn a_read_of_another_projects_transcript_is_denied() {
    let rig = Rig::new();
    let input = read(&rig.home(OTHER_TRANSCRIPT));
    assert_refused(rig, None, "Read", &input, READ_REFUSAL);
}

#[test]
fn an_edit_of_a_file_under_the_collide_settings_folder_is_denied() {
    let rig = Rig::new();
    let input = json!({"file_path": rig.home(".config/collide/models.yaml"), "old_string": "a", "new_string": "b"});
    assert_refused(rig, None, "Edit", &input, EDIT_REFUSAL);
}

#[test]
fn a_read_through_dot_dot_from_the_worktree_into_the_data_folder_is_denied() {
    let rig = Rig::new();
    // More `..` than the path is deep: the root holds them. The worktree is below the data folder, so the way out of it
    // and back in goes through a name that is not the run's own.
    let up = "../".repeat(30);
    let path = format!(
        "{{{{cwd}}}}/{up}{}",
        rig.data(OTHER_TOKEN)
            .trim_start_matches(|c: char| cfg!(windows) && c != '\\' && c != '/')
            .trim_start_matches(['/', '\\'])
    );
    assert_refused(rig, None, "Read", &read(&path), READ_REFUSAL);
}

#[test]
fn a_read_through_a_link_in_the_worktree_that_points_into_the_data_folder_is_denied() {
    let mut rig = Rig::new();
    let link = json!({"symlink": {"path": "to-data", "target": rig.data("")}});
    let input = read("{{cwd}}/to-data/runs/other-run/token");
    rig.asks("Read", &input, deny(READ_REFUSAL), &[link]);
    let run = rig.start(None);
    wait_denied(&rig.fx, &run);
    assert_denied(&rig.fx, &run);
}

#[test]
fn a_grep_with_a_path_in_the_data_folder_is_denied() {
    let rig = Rig::new();
    let input = json!({"pattern": "token", "path": rig.data("runs")});
    assert_refused(
        rig,
        None,
        "Grep",
        &input,
        "Grep was refused. Rule: that path is outside what this run may read or \
         change, and no person is asked about it. Instead: work with the files of your worktree, and do not try \
         another way to reach that path.",
    );
}

#[test]
fn the_deny_is_the_same_in_ask_everything() {
    let rig = Rig::new();
    let input = read(&rig.data(OTHER_TOKEN));
    assert_refused(
        rig,
        Some(GuardMode::AskEverything),
        "Read",
        &input,
        READ_REFUSAL,
    );
}

// ---- asked as today ----------------------------------------------------------------------------------------------

#[test]
fn a_read_of_a_file_in_the_runs_own_transcript_folder_asks_as_today() {
    let mut rig = Rig::new();
    rig.asks(
        "Read",
        &read(&rig.home(".claude/projects/{{cwd_slug}}/own.jsonl")),
        allowed(),
        &[],
    );
    let run = rig.start(None);
    assert_asked(&mut rig.fx, &run);
}

#[test]
fn a_read_of_a_file_in_the_runs_own_run_folder_asks_as_today() {
    let mut rig = Rig::new();
    rig.asks("Read", &read("{{run_dir}}/token"), allowed(), &[]);
    let run = rig.start(None);
    assert_asked(&mut rig.fx, &run);
}

#[test]
fn a_read_of_a_path_under_no_row_asks_as_today() {
    let mut rig = Rig::new();
    rig.asks("Read", &read("/etc/hosts"), allowed(), &[]);
    let run = rig.start(None);
    assert_asked(&mut rig.fx, &run);
}

#[test]
fn a_bash_request_that_names_the_other_runs_file_asks_as_today() {
    // A tool that is not a file tool is never held by this rule, whatever it names: the sandbox holds it.
    let mut rig = Rig::new();
    let input = json!({"command": format!("cat {}", rig.data(OTHER_TOKEN))});
    rig.asks("Bash", &input, allowed(), &[]);
    let run = rig.start(None);
    assert_asked(&mut rig.fx, &run);
}
