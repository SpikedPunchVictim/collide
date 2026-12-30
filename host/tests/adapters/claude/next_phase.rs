//! A run of more than one phase (ts-0361-yk): what follows a phase, what it starts from, what ends the run, and a
//! daemon that stops in a phase or between two.

use super::common::{TempRoot, kill_child_of, wait_until};
use super::file_run::Fixture;
use super::quick_run::{
    call, own_pack, quick, run_get, start, start_params, trust_the_line, wait_item, write_file,
};
use collide_core::agent::Money;
use collide_core::events::{BudgetScope, EventBody};
use collide_core::journal::read_journal_from;
use collide_core::owner::{
    AnswerKind, PhaseSummary, QueueAnswer, QueueAnswerParams, QueueAnswerResult, QueueItem,
    QueueKind, RunStartResult, RunStopResult,
};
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
const THREE: &str = "  three:
    phases:
      make: { role: collide/builder, prompt: make }
      verify: { role: collide/builder, prompt: verify }
      close: { role: collide/builder, prompt: close }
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
    assert!(text.contains("Phase: `verify`"), "{text}");
}

#[test]
fn a_run_whose_budget_is_spent_asks_a_person_and_stopping_ends_it() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(&root, "two", TWO, Some(0.000_001), Vec::new());

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("budget"));
    assert_eq!(item.answers, [AnswerKind::RaiseCap, AnswerKind::Stop]);
    assert!(fx.events().into_iter().any(|body| matches!(
        body,
        EventBody::BudgetExceeded { run: r, scope: BudgetScope::Run } if r == run
    )));
    assert!(fx.events().into_iter().any(|body| matches!(
        body,
        EventBody::AskHumanAsked { run: r, cause, queue_item }
            if r == run && cause == "budget" && queue_item == item.id
    )));

    let result: QueueAnswerResult = call(
        &mut fx,
        "queue.answer",
        &QueueAnswerParams {
            item: item.id,
            answer: QueueAnswer::Stop {},
        },
    );
    assert_eq!(result, QueueAnswerResult::Done {});
    wait_until("the run stops", Duration::from_secs(30), || {
        run_get(&mut fx, &run).summary.state == RunState::Stopped {}
    });
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);
}

fn answer(fx: &mut Fixture, item: &QueueItem, answer: QueueAnswer) -> QueueAnswerResult {
    call(
        fx,
        "queue.answer",
        &QueueAnswerParams {
            item: item.id.clone(),
            answer,
        },
    )
}

fn raise_usd(amount: f64) -> QueueAnswer {
    QueueAnswer::RaiseCap {
        amount: Money {
            amount,
            currency: "USD".to_string(),
        },
    }
}

#[test]
fn crossing_the_total_in_the_second_phase_asks_with_cause_budget_and_raising_goes_on() {
    let root = TempRoot::new();
    // Each fake phase reports $0.0041; total $0.006 lets `make` finish ($0.0041 < $0.006),
    // then `verify` crosses the total ($0.0082 >= $0.006) before `close`.
    let (mut fx, run) = run_of(&root, "three", THREE, Some(0.006), Vec::new());

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("budget"));
    assert_eq!(item.answers, [AnswerKind::RaiseCap, AnswerKind::Stop]);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "verify"]);
    assert!(fx.events().into_iter().any(|body| matches!(
        body,
        EventBody::BudgetExceeded { run: r, scope: BudgetScope::Run } if r == run
    )));

    // Survives a daemon restart while held.
    fx.stop_daemon();
    fx.start_daemon();
    assert_eq!(
        run_get(&mut fx, &run).summary.state,
        RunState::Paused {
            cause: PauseCause::AskHuman
        }
    );
    assert_eq!(wait_item(&mut fx, &run, QueueKind::AskHuman), item);

    // A raise that still does not clear the amount already spent is refused.
    let refused = answer(&mut fx, &item, raise_usd(0.001));
    assert!(
        matches!(refused, QueueAnswerResult::Refused { .. }),
        "{refused:?}"
    );
    assert_eq!(
        answer(&mut fx, &item, raise_usd(0.05)),
        QueueAnswerResult::Done {}
    );

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "verify", "close"]);
    let stored = context(&fx, &run);
    assert!(
        (stored["budget_usd"].as_f64().unwrap() - 0.056).abs() < 1e-9,
        "{stored}"
    );
    assert!(
        (stored["replaced_spent_usd"].as_f64().unwrap() - 0.0082).abs() < 1e-9,
        "{stored}"
    );
}

#[test]
fn a_packs_own_launch_budget_is_in_the_prompt_and_not_counted_by_collide() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[write_file("made.txt", "ok\n")]);
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("make.md"),
        "Review budget: {{ launch.review_budget }}.\n",
    )
    .unwrap();
    own_pack(
        &fx,
        "  own_budget:
    phases:
      make: { role: collide/builder, prompt: make }
      verify: { role: collide/builder, prompt: make }
launch:
  review_budget: { type: integer, minimum: 1, default: 2 }
prompts:
  make: make.md
",
    );
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some("mine/own_budget"));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "verify"]);
    let stored = context(&fx, &run);
    assert!(
        stored["task_text"]
            .as_str()
            .unwrap()
            .contains("Review budget: 2."),
        "{}",
        stored["task_text"]
    );
    assert_eq!(stored["budget_usd"], Value::Null);
}

#[test]
fn a_workflow_phase_that_hits_max_budget_usd_holds_at_ask_human_and_can_be_stopped() {
    use super::fake::recording;
    use super::file_run::Setup;
    use super::quick_run::quick_in;

    let root = TempRoot::new();
    let (mut fx, board, key) = quick_in(Fixture::new(&recording("error-result"), Setup::default()));
    own_pack(&fx, TWO);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/two"));
    params.budget_usd = Some(0.003);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("budget"));
    assert_eq!(item.answers, [AnswerKind::RaiseCap, AnswerKind::Stop]);
    assert!(fx.events().into_iter().any(|body| matches!(
        body,
        EventBody::BudgetExceeded { run: r, scope: BudgetScope::Run } if r == run
    )));
    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Stop {}),
        QueueAnswerResult::Done {}
    );
    wait_until("the run stops", Duration::from_secs(30), || {
        run_get(&mut fx, &run).summary.state == RunState::Stopped {}
    });
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);
    drop(root);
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
        panic!("refused: {:?}", start(&mut fx, &params));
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

fn report_with_result(root: &TempRoot, name: &str, result: &str, cost_usd: f64) -> PathBuf {
    let text = std::fs::read_to_string(super::fake::recording("report")).unwrap();
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            if let Ok(mut value) = serde_json::from_str::<Value>(line)
                && value.pointer("/say/type").and_then(Value::as_str) == Some("result")
            {
                value["say"]["result"] = json!(result);
                value["say"]["total_cost_usd"] = json!(cost_usd);
                value["say"]["model_usage_since_last_result"] = json!({
                    "claude-sonnet": { "costUSD": cost_usd }
                });
                value.to_string()
            } else {
                line.to_string()
            }
        })
        .collect();
    let path = root.join(name);
    std::fs::write(&path, lines.join("\n")).unwrap();
    path
}

fn phase_args(fx: &Fixture, run: &str, phase: &str) -> Vec<String> {
    let path = fx
        .paths()
        .runs_dir
        .join(run)
        .join(phase)
        .join("spec.json");
    let spec: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    spec["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

fn arg_after(args: &[String], flag: &str) -> String {
    let pos = args
        .iter()
        .position(|a| a == flag)
        .unwrap_or_else(|| panic!("missing {flag} in {args:?}"));
    args[pos + 1].clone()
}

fn own_pack_with_role(fx: &Fixture, role_name: &str, workflows: &str) {
    let agents = fx.repo.join(".collide/packs/mine/agents");
    std::fs::create_dir_all(&agents).unwrap();
    std::fs::write(
        agents.join(format!("{role_name}.md")),
        format!("---\nname: {role_name}\ndescription: test role\n---\nFollow instructions.\n"),
    )
    .unwrap();
    own_pack(fx, workflows);
}

const ONE: &str = "  one:
    phases:
      make: { role: collide/builder, prompt: make }
";

const SECTION_RETRY: &str = "  retry:
    phases:
      make: { role: reviewer, prompt: make, outputs: [findings.md], required_sections: [verdict] }
      verify: { role: collide/builder, prompt: verify }
roles:
  reviewer:
    agent: claude
    definition: agents/reviewer.md
    model: fast
";

const ROLE_CAP_RETRY: &str = "  role_cap:
    phases:
      make: { role: reviewer, prompt: make, outputs: [findings.md], required_sections: [verdict] }
      verify: { role: collide/builder, prompt: verify }
roles:
  reviewer:
    agent: claude
    definition: agents/reviewer.md
    model: fast
    budget: { usd: 0.002 }
";

const REVIEW_LIKE: &str = "  review_like:
    phases:
      review: { role: reviewer, prompt: review, outputs: [findings.md], required_sections: [verdict] }
      fix: { role: collide/builder, prompt: fix }
      acceptance: { role: collide/builder, prompt: acceptance }
roles:
  reviewer:
    agent: claude
    definition: agents/reviewer.md
    model: fast
";

#[test]
fn a_section_retry_under_budget_starts_on_a_fresh_phase_key_and_charges_prior_spend() {
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second = report_with_result(&root, "second.jsonl", "### Verdict\nok\n", 0.006);
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", SECTION_RETRY);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/retry"));
    params.budget_usd = Some(0.05);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "make.f", "verify"]);
    let retry_args = phase_args(&fx, &run, "make.f");
    assert!(retry_args.iter().any(|a| a == "--resume"), "{retry_args:?}");
    let left: f64 = arg_after(&retry_args, "--max-budget-usd").parse().unwrap();
    assert!(
        (left - (0.05 - 0.0041)).abs() < 1e-9,
        "expected retry budget 0.0459, got {left} ({retry_args:?})"
    );
}

#[test]
fn a_section_retry_over_budget_holds_and_raising_completes_it() {
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second = report_with_result(&root, "second.jsonl", "### Verdict\nok\n", 0.006);
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", SECTION_RETRY);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/retry"));
    params.budget_usd = Some(0.003);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("budget"));
    assert_eq!(item.answers, [AnswerKind::RaiseCap, AnswerKind::Stop]);
    assert!(fx.events().into_iter().any(|body| matches!(
        body,
        EventBody::BudgetExceeded { run: r, scope: BudgetScope::Run } if r == run
    )));
    assert_eq!(
        answer(&mut fx, &item, raise_usd(0.05)),
        QueueAnswerResult::Done {}
    );

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "make.f", "verify"]);
    let retry_args = phase_args(&fx, &run, "make.f");
    assert!(retry_args.iter().any(|a| a == "--resume"), "{retry_args:?}");
}

#[test]
fn a_workflow_phase_paused_mid_phase_on_budget_survives_restart_and_resumes() {
    use super::fake::recording;
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    let root = TempRoot::new();
    let setup = Setup {
        resumed: Some(recording("report")),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&recording("error-result"), setup));
    own_pack(&fx, ONE);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/one"));
    params.budget_usd = Some(0.003);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("budget"));
    assert_eq!(item.answers, [AnswerKind::RaiseCap, AnswerKind::Stop]);

    fx.stop_daemon();
    fx.start_daemon();
    assert_eq!(
        run_get(&mut fx, &run).summary.state,
        RunState::Paused {
            cause: PauseCause::AskHuman
        }
    );
    assert_eq!(wait_item(&mut fx, &run, QueueKind::AskHuman), item);

    assert_eq!(
        answer(&mut fx, &item, raise_usd(0.05)),
        QueueAnswerResult::Done {}
    );
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make"]);
    drop(root);
}

#[test]
fn proceeding_a_review_ask_human_over_budget_holds_for_budget_instead_of_failing() {
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second = report_with_result(&root, "second.jsonl", "", 0.0082);
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", REVIEW_LIKE);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/review_like"));
    params.budget_usd = Some(0.006);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("ask_incomplete_report"));
    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Proceed {}),
        QueueAnswerResult::Done {}
    );

    let budget_item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(budget_item.detail.as_deref(), Some("budget"));
    assert_eq!(
        budget_item.answers,
        [AnswerKind::RaiseCap, AnswerKind::Stop]
    );
    assert_eq!(
        run_get(&mut fx, &run).summary.state,
        RunState::Paused {
            cause: PauseCause::AskHuman
        }
    );

    assert_eq!(
        answer(&mut fx, &budget_item, raise_usd(0.05)),
        QueueAnswerResult::Done {}
    );
    wait_until("rev.2 runs", Duration::from_secs(30), || {
        names(&phases(&mut fx, &run)).contains(&"rev.2")
    });
}

#[test]
fn dismissing_a_review_ask_human_over_budget_holds_for_budget_instead_of_failing() {
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second = report_with_result(&root, "second.jsonl", "", 0.0082);
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", REVIEW_LIKE);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/review_like"));
    params.budget_usd = Some(0.006);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("ask_incomplete_report"));
    fx.stop_daemon();
    edit_context(&fx, &run, |ctx| {
        ctx["ask_token"] = json!("ask_budget");
    });
    fx.start_daemon();

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Dismiss {}),
        QueueAnswerResult::Done {}
    );

    let budget_item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(budget_item.detail.as_deref(), Some("budget"));
    assert_eq!(
        budget_item.answers,
        [AnswerKind::RaiseCap, AnswerKind::Stop]
    );
    assert_eq!(
        run_get(&mut fx, &run).summary.state,
        RunState::Paused {
            cause: PauseCause::AskHuman
        }
    );

    assert_eq!(
        answer(&mut fx, &budget_item, raise_usd(0.05)),
        QueueAnswerResult::Done {}
    );
    wait_until("acc runs", Duration::from_secs(30), || {
        names(&phases(&mut fx, &run)).contains(&"acc")
    });
    assert!(
        names(&phases(&mut fx, &run)).contains(&"acc"),
        "{:?}",
        names(&phases(&mut fx, &run))
    );
}

#[test]
fn answering_a_review_ask_human_with_text_over_budget_preserves_note_after_restart_and_raise() {
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    const REV_FIX: &str = "  rev_fix:
    phases:
      review: { role: reviewer, prompt: review, outputs: [findings.md], required_sections: [verdict] }
      fix: { role: collide/builder, prompt: fix }
roles:
  reviewer:
    agent: claude
    definition: agents/reviewer.md
    model: fast
";

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second = report_with_result(&root, "second.jsonl", "", 0.0082);
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", REV_FIX);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/rev_fix"));
    params.budget_usd = Some(0.006);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("ask_incomplete_report"));
    // Switch to `ask_reversal` (routes to `fix`, which has no `required_sections` retry) and lower
    // `budget_usd` below the recorded `$0.0041` turn spend so `resume_ask_human` deterministically holds on budget.
    fx.stop_daemon();
    edit_context(&fx, &run, |ctx| {
        ctx["ask_token"] = json!("ask_reversal");
        ctx["budget_usd"] = json!(0.003);
    });
    fx.start_daemon();

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    let note_text = "Check the parser edge case before finishing.";
    assert_eq!(
        answer(
            &mut fx,
            &item,
            QueueAnswer::Text {
                text: note_text.to_string(),
            },
        ),
        QueueAnswerResult::Done {}
    );

    let budget_item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(budget_item.detail.as_deref(), Some("budget"));

    fx.stop_daemon();
    fx.start_daemon();
    let stored_wait = context(&fx, &run)["budget_wait"].clone();
    assert_eq!(stored_wait["kind"], json!("phase"), "{stored_wait}");
    assert_eq!(stored_wait["name"], json!("fix"), "{stored_wait}");
    assert!(
        stored_wait["note"]
            .as_str()
            .is_some_and(|n| n.contains(note_text)),
        "{stored_wait}"
    );
    assert_eq!(wait_item(&mut fx, &run, QueueKind::AskHuman), budget_item);

    assert_eq!(
        answer(&mut fx, &budget_item, raise_usd(0.05)),
        QueueAnswerResult::Done {}
    );
    wait_until("fix runs", Duration::from_secs(30), || {
        names(&phases(&mut fx, &run)).contains(&"fix")
    });
    let task_text = context(&fx, &run)["task_text"].to_string();
    assert!(task_text.contains("## Owner Guidance"), "{task_text}");
    assert!(task_text.contains(note_text), "{task_text}");
}

#[test]
fn a_section_retry_hitting_role_budget_holds_and_raising_completes_it() {
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second = report_with_result(&root, "second.jsonl", "### Verdict\nok\n", 0.006);
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", ROLE_CAP_RETRY);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some("mine/role_cap"));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("budget"));
    assert_eq!(item.answers, [AnswerKind::RaiseCap, AnswerKind::Stop]);
    assert!(fx.events().into_iter().any(|body| matches!(
        body,
        EventBody::BudgetExceeded { run: r, scope: BudgetScope::Phase } if r == run
    )));
    assert_eq!(context(&fx, &run)["budget_usd"], Value::Null);

    let refused = answer(&mut fx, &item, raise_usd(0.001));
    assert!(
        matches!(refused, QueueAnswerResult::Refused { .. }),
        "{refused:?}"
    );
    assert_eq!(
        answer(&mut fx, &item, raise_usd(0.05)),
        QueueAnswerResult::Done {}
    );

    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(names(&phases(&mut fx, &run)), ["make", "make.f", "verify"]);
    let stored = context(&fx, &run);
    assert_eq!(stored["budget_usd"], Value::Null);
    let retry_args = phase_args(&fx, &run, "make.f");
    assert!(retry_args.iter().any(|a| a == "--resume"), "{retry_args:?}");
    let left: f64 = arg_after(&retry_args, "--max-budget-usd").parse().unwrap();
    assert!(
        (left - (0.002 + 0.05 - 0.0041)).abs() < 1e-9,
        "expected role retry budget 0.0479, got {left} ({retry_args:?})"
    );
}

#[test]
fn ask_human_item_stays_in_queue_when_run_cost_fails_on_resume_or_dismiss() {
    use super::file_run::{Fixture, Setup};
    use super::quick_run::quick_in;

    const REV_BUDGET: &str = "  rev_budget:
    phases:
      review: { role: reviewer, prompt: review, outputs: [findings.md], required_sections: [verdict] }
      fix: { role: collide/builder, prompt: fix }
      acceptance: { role: collide/builder, prompt: acceptance }
roles:
  reviewer:
    agent: claude
    definition: agents/reviewer.md
    model: fast
";

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second_text = std::fs::read_to_string(super::fake::recording("report")).unwrap();
    let second_lines: Vec<String> = second_text
        .lines()
        .map(|line| {
            if let Ok(mut value) = serde_json::from_str::<Value>(line)
                && value.pointer("/say/type").and_then(Value::as_str) == Some("result")
            {
                value["say"]["result"] = json!("");
                if let Some(obj) = value["say"].as_object_mut() {
                    obj.remove("total_cost_usd");
                }
                value.to_string()
            } else {
                line.to_string()
            }
        })
        .collect();
    let second = root.join("second-no-cost.jsonl");
    std::fs::write(&second, second_lines.join("\n")).unwrap();
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", REV_BUDGET);
    trust_the_line(&mut fx, &board);
    let mut params = start_params(&board, &[&key], Some("mine/rev_budget"));
    params.budget_usd = Some(0.05);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.detail.as_deref(), Some("ask_incomplete_report"));
    // Switch to `ask_budget` with an explicit round budget; `rev.f` has no USD cost so `run_cost` returns Err.
    fx.stop_daemon();
    edit_context(&fx, &run, |ctx| {
        ctx["ask_token"] = json!("ask_budget");
        ctx["review_budget_rounds"] = json!(5);
    });
    fx.start_daemon();

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    // `resume_ask_human` via Text must refuse, restore the Queue item, and not mutate `review_budget_rounds`.
    let refused_resume = answer(
        &mut fx,
        &item,
        QueueAnswer::Text {
            text: "2".to_string(),
        },
    );
    assert!(
        matches!(refused_resume, QueueAnswerResult::Refused { .. }),
        "{refused_resume:?}"
    );
    assert_eq!(wait_item(&mut fx, &run, QueueKind::AskHuman), item);
    assert_eq!(context(&fx, &run)["review_budget_rounds"], json!(5));

    // `dismiss_ask_human` via Dismiss must also refuse and restore the Queue item.
    let refused_dismiss = answer(&mut fx, &item, QueueAnswer::Dismiss {});
    assert!(
        matches!(refused_dismiss, QueueAnswerResult::Refused { .. }),
        "{refused_dismiss:?}"
    );
    assert_eq!(wait_item(&mut fx, &run, QueueKind::AskHuman), item);
    assert_eq!(context(&fx, &run)["review_budget_rounds"], json!(5));

    // Verify in-memory `review_budget_rounds` stayed at 5 (not 7) by recording a USD cost for `rev.f`
    // and answering `Text { "3" }`, which should raise it to 8 (5 + 3), not 10 (5 + 2 + 3).
    {
        use collide_core::agent::{AgentEvent, Money, Usage, UsageQuality, UsageScope};
        let store = Store::open(&fx.paths().store_dir).unwrap();
        let event = AgentEvent::Usage {
            usage: Usage {
                scope: UsageScope::Turn,
                quality: UsageQuality::Exact,
                input: None,
                output: None,
                cache_read: None,
                cache_write: None,
                cache_write_1h: None,
                cache_write_5m: None,
                thought: None,
                context_used: None,
                context_size: None,
                cost: Some(Money {
                    amount: 0.005,
                    currency: "USD".to_string(),
                }),
                model_time_ms: None,
                first_answer_ms: None,
                model: None,
            },
        };
        store
            .record_agent_events(&run, "rev.f", &[(0, &event)])
            .unwrap();
    }
    assert_eq!(
        answer(
            &mut fx,
            &item,
            QueueAnswer::Text {
                text: "3".to_string(),
            },
        ),
        QueueAnswerResult::Done {}
    );
    wait_until("fix runs", Duration::from_secs(30), || {
        names(&phases(&mut fx, &run)).contains(&"fix")
    });
    assert_eq!(context(&fx, &run)["review_budget_rounds"], json!(8));
}

#[test]
fn dismissing_ask_acceptance_writes_handoff_note() {
    use super::file_run::Setup;
    use super::quick_run::quick_in;

    const REV: &str = "  rev_accept:
    phases:
      review: { role: reviewer, prompt: review, outputs: [findings.md], required_sections: [verdict] }
      fix: { role: collide/builder, prompt: fix }
      acceptance: { role: collide/builder, prompt: acceptance }
roles:
  reviewer:
    agent: claude
    definition: agents/reviewer.md
    model: fast
";

    let root = TempRoot::new();
    let first = report_with_result(&root, "first.jsonl", "", 0.0041);
    let second = report_with_result(&root, "second.jsonl", "", 0.0041);
    let setup = Setup {
        resumed: Some(second),
        ..Setup::default()
    };
    let (mut fx, board, key) = quick_in(Fixture::new(&first, setup));
    own_pack_with_role(&fx, "reviewer", REV);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some("mine/rev_accept"));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };

    let _item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    fx.stop_daemon();
    edit_context(&fx, &run, |ctx| {
        ctx["ask_token"] = json!("ask_acceptance");
    });
    fx.start_daemon();

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Dismiss {}),
        QueueAnswerResult::Done {}
    );
    wait_until("run ends closed", Duration::from_secs(30), || {
        matches!(
            run_get(&mut fx, &run).summary.state,
            RunState::Ended { ref outcome } if outcome.as_str() == "closed"
        )
    });
    let record = super::quick_run::record_of(&mut fx, &run);
    let handoff = record
        .handoff_note_path
        .expect("dismiss_ask_human writes handoff.md");
    assert!(
        std::path::Path::new(&handoff).is_file(),
        "missing handoff note at {handoff}"
    );
}
