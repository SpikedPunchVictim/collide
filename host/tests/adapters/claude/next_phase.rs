//! A run of more than one phase (ts-0361-yk): what follows a phase, what it starts from, what ends the run, and a
//! daemon that stops in a phase or between two.

use super::common::{TempRoot, kill_child_of, wait_until};
use super::file_run::Fixture;
use super::quick_run::{
    call, own_pack, quick, run_get, start, start_params, trust_the_line, wait_item, write_file,
};
use collide_core::journal::read_journal_from;
use collide_core::owner::{PhaseSummary, QueueKind, RunStartResult, RunStopResult};
use collide_core::state::{PauseCause, RunState};
use collide_host::phases::PhaseKey;
use collide_host::shim::files;
use collide_host::store::Store;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

const TWO: &str = "  two:
    phases:
      make: { role: collide/builder, prompt: make }
      verify: { role: collide/builder, prompt: verify }
";
const AROUND: &str = "  around:
    phases:
      make: { role: collide/builder, prompt: make }
      verify: { role: collide/builder, prompt: verify, then: make }
";

/// A run of `mine/<name>` whose agent writes a file in each phase, after `steps`.
fn run_of(
    root: &TempRoot,
    name: &str,
    workflows: &str,
    budget_usd: Option<f64>,
    mut steps: Vec<Value>,
) -> (Fixture, String) {
    steps.push(write_file("made.txt", "ok\n"));
    let (mut fx, board, key) = quick(root, &steps);
    own_pack(&fx, workflows);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some(&format!("mine/{name}")));
    params.budget_usd = budget_usd;
    match start(&mut fx, &params) {
        RunStartResult::Started { run } => (fx, run),
        RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
    }
}

fn phases(fx: &mut Fixture, run: &str) -> Vec<PhaseSummary> {
    run_get(fx, run).summary.phases
}

fn names(phases: &[PhaseSummary]) -> Vec<&str> {
    phases.iter().map(|phase| phase.name.as_str()).collect()
}

fn context(fx: &Fixture, run: &str) -> Value {
    let store = Store::open(&fx.paths().store_dir).unwrap();
    let contexts = store.run_contexts().unwrap();
    let (_, json) = contexts.iter().find(|(of, _)| of == run).unwrap();
    serde_json::from_str(json).unwrap()
}

/// Editing sorts the stored maps by key, so the phases of these workflows are in that order already.
fn edit_context(fx: &Fixture, run: &str, edit: impl FnOnce(&mut Value)) {
    let mut stored = context(fx, run);
    edit(&mut stored);
    Store::open(&fx.paths().store_dir)
        .unwrap()
        .set_run_context(run, &stored.to_string())
        .unwrap();
}

/// A run held in its first phase until the file it gives is made, with the daemon stopped.
fn held(root: &TempRoot, name: &str, workflows: &str) -> (Fixture, String, PathBuf) {
    let release = root.join("release");
    let (mut fx, run) = run_of(
        root,
        name,
        workflows,
        None,
        vec![json!({"wait_file": release})],
    );
    // Not only started, but kept as started: a daemon that stops before that has a start to try again.
    let make = PhaseKey::new(&run, "make").unwrap();
    wait_until("the first phase runs", Duration::from_secs(30), || {
        fx.phases.shim_pid(&make).is_some()
            && context(&fx, &run)["run_state"] == json!({"state": "running"})
            && context(&fx, &run)["workspace_state"] == json!("in_use")
    });
    fx.stop_daemon();
    (fx, run, release)
}

#[test]
fn the_second_phase_starts_from_what_the_first_one_committed() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(&root, "two", TWO, None, Vec::new());

    wait_item(&mut fx, &run, QueueKind::Review);

    let ran = phases(&mut fx, &run);
    assert_eq!(names(&ran), ["make", "verify"]);
    assert_ne!(
        ran[0].start_head, ran[0].end_head,
        "what it left is committed"
    );
    assert_eq!(ran[1].start_head, ran[0].end_head);
    let text = context(&fx, &run)["task_text"].to_string();
    assert!(text.contains("the phase `verify`"), "{text}");
}

#[test]
fn a_run_whose_budget_is_spent_goes_to_its_review_without_the_next_phase() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(&root, "two", TWO, Some(0.000_001), Vec::new());

    wait_item(&mut fx, &run, QueueKind::Review);

    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);
}

#[test]
fn a_daemon_that_stops_in_a_phase_goes_on_to_the_next_one_when_it_is_back() {
    let root = TempRoot::new();
    let (mut fx, run, release) = held(&root, "two", TWO);

    std::fs::write(release, "").unwrap();
    fx.start_daemon();

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "verify"]);
}

/// A run whose daemon stopped after it chose `verify` and before it started it.
fn between_phases(root: &TempRoot) -> (Fixture, String) {
    let (fx, run, release) = held(root, "two", TWO);
    let make = fx.paths().runs_dir.join(&run).join("make");
    kill_child_of(&make);
    wait_until("the first phase ends", Duration::from_secs(30), || {
        make.join("exit.json").exists()
    });
    std::fs::write(release, "").unwrap();
    edit_context(&fx, &run, |context| {
        context["phase"] = json!("verify");
        context["rounds"]["verify"] = json!(1);
        context["phase_due"] = json!(true);
        context["workspace_state"] = json!("ready");
        context["session_id"] = json!("00000000-0000-4000-8000-000000000001");
    });
    (fx, run)
}

#[test]
fn a_daemon_that_stopped_between_two_phases_starts_the_one_that_was_due() {
    let root = TempRoot::new();
    let (mut fx, run) = between_phases(&root);

    fx.start_daemon();

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "verify"]);
    assert_eq!(context(&fx, &run)["phase_due"], json!(false));
}

#[test]
fn a_run_can_be_stopped_between_two_phases() {
    let root = TempRoot::new();
    let (mut fx, run) = between_phases(&root);
    // The phase waits for the base environment, which the shell takes this long to give.
    let script = std::fs::read_to_string(&fx.shell).unwrap();
    std::fs::write(&fx.shell, script.replacen("sleep ", "sleep 5\nsleep ", 1)).unwrap();
    fx.start_daemon();

    let stopped: RunStopResult = call(&mut fx, "run.stop", &json!({ "run": run }));

    assert_eq!(stopped.state, RunState::Stopped {});
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);
}

fn wait_held(fx: &mut Fixture, run: &str) {
    wait_until("the run is held", Duration::from_secs(30), || {
        run_get(fx, run).summary.state
            == RunState::Paused {
                cause: PauseCause::Person,
            }
    });
}

#[test]
fn a_run_paused_between_two_phases_starts_the_next_one_only_when_it_is_carried_on() {
    let root = TempRoot::new();
    let (mut fx, run) = between_phases(&root);
    let script = std::fs::read_to_string(&fx.shell).unwrap();
    std::fs::write(&fx.shell, script.replacen("sleep ", "sleep 3\nsleep ", 1)).unwrap();
    fx.start_daemon();

    let _: Value = call(&mut fx, "run.pause", &json!({ "run": run }));
    wait_held(&mut fx, &run);
    fx.stop_daemon();
    fx.start_daemon();
    wait_held(&mut fx, &run);
    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);

    let _: Value = call(&mut fx, "run.resume", &json!({ "run": run }));
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "verify"]);
}

#[test]
fn a_phase_that_ends_before_its_pause_comes_is_followed_by_the_hold() {
    let root = TempRoot::new();
    let (mut fx, run, release) = held(&root, "two", TWO);
    edit_context(&fx, &run, |context| context["pause_asked"] = json!(true));
    std::fs::write(release, "").unwrap();
    let journal = fx
        .paths()
        .runs_dir
        .join(&run)
        .join("make")
        .join(files::JOURNAL);
    wait_until("the agent ends its turn", Duration::from_secs(30), || {
        let bytes = std::fs::read(&journal).unwrap();
        read_journal_from(&bytes, 0)
            .records
            .iter()
            .any(|record| String::from_utf8_lossy(&record.bytes).contains("\"type\":\"result\""))
    });

    fx.start_daemon();

    wait_held(&mut fx, &run);
    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);
    let _: Value = call(&mut fx, "run.resume", &json!({ "run": run }));
    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn a_workflow_that_goes_around_without_end_is_stopped_for_its_review() {
    let root = TempRoot::new();
    let (mut fx, run, release) = held(&root, "around", AROUND);
    edit_context(&fx, &run, |context| {
        context["rounds"]["verify"] = json!(19);
    });

    std::fs::write(release, "").unwrap();
    fx.start_daemon();

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(
        names(&phases(&mut fx, &run)),
        ["make", "verify.20", "make.2"]
    );
}

#[test]
fn a_phase_is_prompted_from_its_template_with_launch_values_and_a_missing_artifact_fails_it() {
    let root = TempRoot::new();
    let release = root.join("release");
    let (mut fx, board, key) = quick(&root, &[json!({"wait_file": release})]);
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(pack.join("make.md"), "Make {{ launch.size }} of them.\n").unwrap();
    own_pack(
        &fx,
        "  gap:
    phases:
      make: { role: collide/builder, prompt: make }
      verify: { role: collide/builder, prompt: { artifact: make/brief.md } }
launch:
  size: { type: integer, default: 4 }
prompts:
  make: make.md
",
    );
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/gap"));
    params
        .launch
        .insert("size".to_string(), Value::String("two".to_string()));
    let RunStartResult::Refused { problems } = start(&mut fx, &params) else {
        panic!("a launch value of the wrong type started a run");
    };
    assert!(problems[0].message.contains("`size`"), "{problems:?}");
    params.launch.insert("size".to_string(), json!(7));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused");
    };

    let stored = context(&fx, &run);
    let goal = stored["goal"].as_str().unwrap();
    assert!(!goal.is_empty() && !goal.contains("Make 7"), "{goal}");
    assert_eq!(
        stored["task_text"],
        json!(format!("Make 7 of them.\n\n---\n\n{goal}"))
    );
    std::fs::write(&release, "").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);

    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);
    let stored = context(&fx, &run);
    let reason = stored["prompt_error"].as_str().unwrap();
    assert!(reason.contains("`make/brief.md` is missing"), "{reason}");
}
