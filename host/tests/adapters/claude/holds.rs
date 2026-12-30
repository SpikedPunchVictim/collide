//! A run held for a person (ts-0367-jn): a `human` phase, an `ask_human` with its cause and a gate that could not
//! check, each answer, and a daemon that stops while the run waits.

use super::common::{TempRoot, wait_until};
use super::file_run::{Fixture, Setup};
use super::quick_run::{
    call, own_pack, quick_in, record_of, report_with, run_get, start, start_params, trust_the_line,
    wait_item, write_file,
};
use collide_core::events::EventBody;
use collide_core::owner::{
    QueueAnswer, QueueAnswerParams, QueueAnswerResult, QueueItem, QueueKind, RunQuestionKind,
    RunStartResult, RunStopResult, TaskGetParams, TaskGetResult,
};
use collide_core::state::{PauseCause, RunState};
use serde_json::json;
use std::path::PathBuf;
use std::time::Duration;

const APPROVE: &str = "  approve:
    phases:
      make: { role: collide/builder, prompt: make, then: check }
      check:
        human: Is it right?
        show: [make/notes.md]
        on: { accept: verify, reject: { end: rejected } }
      verify: { role: collide/builder, prompt: verify }
";

const BLOCKED: &str = "  blocked:
    phases:
      make: { role: collide/builder, prompt: make, then: check }
      check:
        human: Is it right?
        on: { accept: publish }
      publish: { script: next.js }
";

const DECIDE: &str = "  decide:
    phases:
      make:
        role: collide/builder
        prompt: make
        then: { script: next.js, tokens: [verify, unsure], on: { verify: verify, unsure: ask_human }, show: [make/notes.md] }
      verify: { role: collide/builder, prompt: verify }
";

const GATED: &str = "  gated:
    phases:
      make: { role: collide/builder, prompt: make, gates: [env], then: verify }
      verify: { role: collide/builder, prompt: verify }
gates:
  env: { script: env.js }
";

fn answers_with(result: &str) -> String {
    format!(
        "import fs from 'node:fs';\nfs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({result}));\n"
    )
}

/// Shell profile snippet that puts this machine's `node` directory on the daemon's captured `PATH`.
fn node_setup() -> Setup {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dir = std::env::split_paths(&path)
        .find(|dir| collide_host::os::program_in(dir, "node").is_some())
        .expect("node is on the PATH");
    Setup {
        profile: format!("export PATH=\"$PATH:{}\"", dir.display()),
        ..Setup::default()
    }
}

fn quick_with_node(root: &TempRoot) -> (Fixture, String, String) {
    quick_in(Fixture::new(
        &report_with(root, &[write_file("made.txt", "ok\n")]),
        node_setup(),
    ))
}

/// A run of `mine/<name>`, and the file whose presence says the gate's environment is back.
fn run_of(root: &TempRoot, name: &str, workflows: &str) -> (Fixture, String, PathBuf) {
    let (mut fx, board, key) = quick_with_node(root);
    let back = root.join("environment-back");
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("next.js"),
        answers_with("{ status: 'ok', outputs: { token: 'unsure' } }"),
    )
    .unwrap();
    let back_text = serde_json::to_string(&back).unwrap();
    std::fs::write(
        pack.join("env.js"),
        answers_with(&format!(
            "{{ status: fs.existsSync({back_text}) ? 'ok' : 'unverified', message: 'the lanes are down' }}"
        )),
    )
    .unwrap();
    own_pack(&fx, workflows);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some(&format!("mine/{name}")));
    match start(&mut fx, &params) {
        RunStartResult::Started { run } => (fx, run, back),
        RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
    }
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

fn token(token: &str) -> QueueAnswer {
    QueueAnswer::Text {
        text: token.to_string(),
    }
}

fn names(fx: &mut Fixture, run: &str) -> Vec<String> {
    let phases = run_get(fx, run).summary.phases;
    phases.into_iter().map(|phase| phase.name).collect()
}

fn restart(fx: &mut Fixture) {
    fx.stop_daemon();
    fx.start_daemon_with(node_setup());
}

fn assert_held(fx: &mut Fixture, run: &str) {
    assert_eq!(
        run_get(fx, run).summary.state,
        RunState::Paused {
            cause: PauseCause::AskHuman
        }
    );
    assert_eq!(names(fx, run), ["make"]);
}

fn causes(fx: &Fixture) -> Vec<String> {
    fx.events()
        .into_iter()
        .filter_map(|body| match body {
            EventBody::AskHumanAsked { cause, .. } => Some(cause),
            _ => None,
        })
        .collect()
}

fn wait_end(fx: &mut Fixture, run: &str) -> Vec<String> {
    wait_item(fx, run, QueueKind::Review);
    names(fx, run)
}

#[test]
fn a_human_phase_takes_one_of_its_tokens_after_a_restart() {
    let root = TempRoot::new();
    let (mut fx, run, _) = run_of(&root, "approve", APPROVE);
    let item = wait_item(&mut fx, &run, QueueKind::HumanPhase);
    assert_eq!(item.title, "Is it right?");
    assert_eq!(item.show, ["make/notes.md"]);
    assert_eq!(item.tokens, ["accept", "reject"]);

    restart(&mut fx);
    assert_held(&mut fx, &run);
    assert_eq!(wait_item(&mut fx, &run, QueueKind::HumanPhase), item);
    let refused = answer(&mut fx, &item, token("maybe"));
    assert!(
        matches!(refused, QueueAnswerResult::Refused { .. }),
        "{refused:?}"
    );
    assert_eq!(
        answer(&mut fx, &item, token("accept")),
        QueueAnswerResult::Done {}
    );

    assert_eq!(wait_end(&mut fx, &run), ["make", "verify"]);
}

#[test]
fn a_human_token_can_end_the_run() {
    let root = TempRoot::new();
    let (mut fx, run, _) = run_of(&root, "approve", APPROVE);
    let item = wait_item(&mut fx, &run, QueueKind::HumanPhase);

    assert_eq!(
        answer(&mut fx, &item, token("reject")),
        QueueAnswerResult::Done {}
    );

    assert_eq!(wait_end(&mut fx, &run), ["make"]);
    let handoff = record_of(&mut fx, &run)
        .handoff_note_path
        .expect("end_held_state writes handoff.md on Ended");
    assert!(
        std::path::Path::new(&handoff).is_file(),
        "missing handoff note at {handoff}"
    );
}

#[test]
fn an_answer_that_leads_to_a_phase_that_cannot_start_sends_the_run_to_its_review() {
    let root = TempRoot::new();
    let (mut fx, run, _) = run_of(&root, "blocked", BLOCKED);
    let item = wait_item(&mut fx, &run, QueueKind::HumanPhase);

    assert_eq!(
        answer(&mut fx, &item, token("accept")),
        QueueAnswerResult::Done {}
    );

    assert_eq!(wait_end(&mut fx, &run), ["make"]);
    let handoff = record_of(&mut fx, &run)
        .handoff_note_path
        .expect("end_held_state writes handoff.md on Failed");
    assert!(
        std::path::Path::new(&handoff).is_file(),
        "missing handoff note at {handoff}"
    );
}

#[test]
fn an_ask_human_records_its_decision_token_and_takes_another_one_after_a_restart() {
    let root = TempRoot::new();
    let (mut fx, run, _) = run_of(&root, "decide", DECIDE);
    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.tokens, ["verify"]);
    assert_eq!(item.show, ["make/notes.md"]);
    assert_eq!(causes(&fx), ["decision:unsure"]);

    restart(&mut fx);
    assert_held(&mut fx, &run);
    assert_eq!(
        answer(&mut fx, &item, token("verify")),
        QueueAnswerResult::Done {}
    );

    assert_eq!(wait_end(&mut fx, &run), ["make", "verify"]);
}

#[test]
fn an_unverified_gate_holds_the_run_and_a_retry_passes_once_the_environment_is_back() {
    let root = TempRoot::new();
    let (mut fx, run, back) = run_of(&root, "gated", GATED);
    let item = wait_item(&mut fx, &run, QueueKind::Unverified);
    assert!(item.title.contains("the lanes are down"), "{}", item.title);

    restart(&mut fx);
    assert_held(&mut fx, &run);
    // Still away: it is held again.
    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Retry {}),
        QueueAnswerResult::Done {}
    );
    let item = wait_item(&mut fx, &run, QueueKind::Unverified);
    assert_eq!(names(&mut fx, &run), ["make"]);
    std::fs::write(back, "").unwrap();
    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Retry {}),
        QueueAnswerResult::Done {}
    );

    assert_eq!(wait_end(&mut fx, &run), ["make", "verify"]);
}

#[test]
fn an_unverified_gate_can_be_passed_over() {
    let root = TempRoot::new();
    let (mut fx, run, _) = run_of(&root, "gated", GATED);
    let item = wait_item(&mut fx, &run, QueueKind::Unverified);

    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Proceed {}),
        QueueAnswerResult::Done {}
    );

    assert_eq!(wait_end(&mut fx, &run), ["make", "verify"]);
}

#[test]
fn stop_ends_a_held_run_after_a_restart() {
    let root = TempRoot::new();
    let (mut fx, run, _) = run_of(&root, "gated", GATED);
    let item = wait_item(&mut fx, &run, QueueKind::Unverified);
    restart(&mut fx);

    assert_eq!(
        answer(&mut fx, &item, QueueAnswer::Stop {}),
        QueueAnswerResult::Done {}
    );

    wait_until("the run stops", Duration::from_secs(30), || {
        run_get(&mut fx, &run).summary.state == RunState::Stopped {}
    });
    assert_eq!(wait_end(&mut fx, &run), ["make"]);
}

#[test]
fn run_stop_ends_a_run_held_at_a_human_phase() {
    let root = TempRoot::new();
    let (mut fx, run, _) = run_of(&root, "approve", APPROVE);
    wait_item(&mut fx, &run, QueueKind::HumanPhase);

    let stopped: RunStopResult = call(&mut fx, "run.stop", &json!({ "run": run }));

    assert_eq!(stopped.state, RunState::Stopped {});
    assert_eq!(wait_end(&mut fx, &run), ["make"]);
}

#[test]
fn run_stop_stops_a_running_gate_and_what_it_started() {
    let root = TempRoot::new();
    let pids = root.join("gate-pids");
    let (mut fx, board, key) = quick_with_node(&root);
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    let pids_text = serde_json::to_string(&pids).unwrap();
    std::fs::write(
        pack.join("env.js"),
        format!(
            "import {{ spawn }} from 'node:child_process';\nimport fs from 'node:fs';\n\
             const child = spawn(process.execPath, ['-e', 'setInterval(() => {{}}, 1000)'], \
             {{ stdio: 'ignore' }});\nfs.writeFileSync({pids_text}, `${{process.pid}} ${{child.pid}}\\n`);\n\
             setInterval(() => {{}}, 1000);\n"
        ),
    )
    .unwrap();
    own_pack(&fx, GATED);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some("mine/gated"));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused");
    };
    let written = || std::fs::read_to_string(&pids).unwrap_or_default();
    wait_until("the gate to start", Duration::from_secs(30), || {
        written().ends_with('\n')
    });

    let stopped: RunStopResult = call(&mut fx, "run.stop", &json!({ "run": run }));

    assert_eq!(stopped.state, RunState::Stopped {});
    assert!(stopped.signalled >= 2, "{}", stopped.signalled);
    assert!(stopped.survivors.is_empty());
    for pid in written().split_whitespace() {
        wait_until(
            "the gate's process to be gone",
            Duration::from_secs(30),
            || {
                !std::process::Command::new("kill")
                    .args(["-0", pid])
                    .status()
                    .unwrap()
                    .success()
            },
        );
    }
    assert_eq!(wait_end(&mut fx, &run), ["make"]);
}

/// macOS hides the environment of `/bin/sh`, so its run marker cannot find it: the stop needs the gate's own process.
#[test]
fn run_stop_stops_a_shell_script_gate_and_what_it_started() {
    let root = TempRoot::new();
    let pids = root.join("gate-pids");
    let (mut fx, board, key) = quick_with_node(&root);
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    let script = pack.join("env.sh");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nsleep 600 &\necho \"$$ $!\" > '{}'\nwait\n",
            pids.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    own_pack(&fx, &GATED.replace("env.js", "env.sh"));
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some("mine/gated"));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused");
    };
    let written = || std::fs::read_to_string(&pids).unwrap_or_default();
    wait_until("the gate to start", Duration::from_secs(30), || {
        written().ends_with('\n')
    });

    let stopped: RunStopResult = call(&mut fx, "run.stop", &json!({ "run": run }));

    assert_eq!(stopped.state, RunState::Stopped {});
    assert!(stopped.signalled >= 2, "{}", stopped.signalled);
    assert!(stopped.survivors.is_empty());
    for pid in written().split_whitespace() {
        wait_until(
            "the gate's process to be gone",
            Duration::from_secs(30),
            || {
                !std::process::Command::new("kill")
                    .args(["-0", pid])
                    .status()
                    .unwrap()
                    .success()
            },
        );
    }
}

fn task_get(fx: &mut Fixture, board: &str, key: &str) -> TaskGetResult {
    call(
        fx,
        "task.get",
        &TaskGetParams {
            board: board.to_string(),
            id: key.to_string(),
            checkout: None,
        },
    )
}

#[test]
fn answering_a_run_question_from_the_task_records_it_and_two_answers_at_once_apply_one() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick_with_node(&root);
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("next.js"),
        answers_with("{ status: 'ok', outputs: { token: 'unsure' } }"),
    )
    .unwrap();
    own_pack(&fx, DECIDE);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some("mine/decide"));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused");
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    assert_eq!(item.task.as_deref(), Some(key.as_str()));

    // Before answering, `task.get` lists the open question with run, phase, time, and no answer yet.
    let before = task_get(&mut fx, &board, &key);
    assert_eq!(before.questions.len(), 1);
    let q = &before.questions[0];
    assert_eq!(q.kind, RunQuestionKind::AskHuman);
    assert_eq!(q.run, run);
    assert!(q.phase.is_some());
    assert!(q.asked_ms > 0);
    assert_eq!(q.tokens, ["verify"]);
    assert_eq!(q.answer, None);
    assert_eq!(q.answered_by, None);

    // Send two answers concurrently: exactly one applies and the other is refused.
    let paths = fx.paths();
    let mut client1 = collide_host::owner_client::OwnerClient::connect(&paths, "drawer-1").unwrap();
    let mut client2 = collide_host::owner_client::OwnerClient::connect(&paths, "drawer-2").unwrap();
    let item_id = item.id.clone();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let b1 = barrier.clone();
    let id1 = item_id.clone();
    let t1 = std::thread::spawn(move || {
        b1.wait();
        client1.call::<_, QueueAnswerResult>(
            "queue.answer",
            &QueueAnswerParams {
                item: id1,
                answer: token("verify"),
            },
            None,
        )
    });
    let id2 = item_id.clone();
    let t2 = std::thread::spawn(move || {
        barrier.wait();
        client2.call::<_, QueueAnswerResult>(
            "queue.answer",
            &QueueAnswerParams {
                item: id2,
                answer: token("verify"),
            },
            None,
        )
    });
    let r1 = t1.join().unwrap();
    let r2 = t2.join().unwrap();
    let applied = [&r1, &r2]
        .iter()
        .filter(|r| matches!(r, Ok(QueueAnswerResult::Done {})))
        .count();
    let rejected = [&r1, &r2]
        .iter()
        .filter(|r| matches!(r, Ok(QueueAnswerResult::Refused { .. }) | Err(_)))
        .count();
    assert_eq!(applied, 1, "expected exactly one applied: {r1:?}, {r2:?}");
    assert_eq!(rejected, 1, "expected exactly one rejected: {r1:?}, {r2:?}");

    // Queue item is cleared and run resumes to verify and ends at review.
    let queue_now: collide_core::owner::QueueListResult = call(
        &mut fx,
        "queue.list",
        &collide_core::owner::QueueListParams {
            board: None,
            run: Some(run.clone()),
            kinds: vec![QueueKind::AskHuman],
        },
    );
    assert!(queue_now.items.is_empty());
    assert_eq!(wait_end(&mut fx, &run), ["make", "verify"]);

    // `task.get` now lists the answered question with who answered and when.
    let after = task_get(&mut fx, &board, &key);
    assert_eq!(after.questions.len(), 1);
    let q = &after.questions[0];
    assert_eq!(q.answer.as_deref(), Some("verify"));
    assert_eq!(q.answered_by.as_deref(), Some("person"));
    assert!(q.answered_ms.is_some());
}

#[test]
fn a_permission_prompt_is_never_listed_as_a_task_question() {
    let root = TempRoot::new();
    let command = "echo hi";
    let expected = json!({"behavior": "allow", "updatedInput": {"command": command, "description": "Print hi"}});
    let recording = super::pause::edited(&root, "permission-request", |line| {
        if line.starts_with('#') {
            return None;
        }
        let mut step: serde_json::Value = serde_json::from_str(line).expect("a recording line is JSON");
        if let Some(sent) = step.pointer_mut("/say/request") {
            sent["input"]["command"] = json!(command);
        }
        if step.pointer("/expect/type") == Some(&json!("control_response")) {
            step = json!({"expect": {"type": "control_response", "response": {
                "subtype": "success", "request_id": "req-01", "response": expected}}});
        }
        Some(step.to_string())
    });
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, Setup::default()));
    let params = start_params(&board, &[&key], None);
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused");
    };
    let perm = wait_item(&mut fx, &run, QueueKind::Permission);
    let during = task_get(&mut fx, &board, &key);
    assert!(
        during.questions.is_empty(),
        "permission prompt must not be listed: {:?}",
        during.questions
    );
    assert_eq!(
        answer(
            &mut fx,
            &perm,
            QueueAnswer::Permission {
                reply: collide_core::agent::PermissionReply::Allow {}
            }
        ),
        QueueAnswerResult::Done {}
    );
    wait_end(&mut fx, &run);
    let after = task_get(&mut fx, &board, &key);
    assert!(
        after.questions.is_empty(),
        "answered permission prompt must not be listed: {:?}",
        after.questions
    );
}

#[test]
fn concurrent_stop_and_token_answer_on_a_waiting_question_apply_one() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick_with_node(&root);
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("next.js"),
        answers_with("{ status: 'ok', outputs: { token: 'unsure' } }"),
    )
    .unwrap();
    own_pack(&fx, DECIDE);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some("mine/decide"));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused");
    };

    let item = wait_item(&mut fx, &run, QueueKind::AskHuman);
    let paths = fx.paths();
    let mut stop_client = collide_host::owner_client::OwnerClient::connect(&paths, "stop-1").unwrap();
    let mut text_client = collide_host::owner_client::OwnerClient::connect(&paths, "text-1").unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let b1 = barrier.clone();
    let id1 = item.id.clone();
    let stop_thread = std::thread::spawn(move || {
        b1.wait();
        stop_client.call::<_, QueueAnswerResult>(
            "queue.answer",
            &QueueAnswerParams {
                item: id1,
                answer: QueueAnswer::Stop {},
            },
            None,
        )
    });
    let id2 = item.id.clone();
    let text_thread = std::thread::spawn(move || {
        barrier.wait();
        text_client.call::<_, QueueAnswerResult>(
            "queue.answer",
            &QueueAnswerParams {
                item: id2,
                answer: token("verify"),
            },
            None,
        )
    });
    let stop_res = stop_thread.join().unwrap();
    let text_res = text_thread.join().unwrap();
    let applied = [&stop_res, &text_res]
        .iter()
        .filter(|r| matches!(r, Ok(QueueAnswerResult::Done {})))
        .count();
    let rejected = [&stop_res, &text_res]
        .iter()
        .filter(|r| matches!(r, Ok(QueueAnswerResult::Refused { .. }) | Err(_)))
        .count();
    assert_eq!(
        applied, 1,
        "expected exactly one winner: stop={stop_res:?}, text={text_res:?}"
    );
    assert_eq!(
        rejected, 1,
        "expected exactly one rejected: stop={stop_res:?}, text={text_res:?}"
    );

    let queue_now: collide_core::owner::QueueListResult = call(
        &mut fx,
        "queue.list",
        &collide_core::owner::QueueListParams {
            board: None,
            run: Some(run.clone()),
            kinds: vec![QueueKind::AskHuman],
        },
    );
    assert!(queue_now.items.is_empty());

    let phases_ran = wait_end(&mut fx, &run);
    let final_state = run_get(&mut fx, &run).summary.state;
    if matches!(stop_res, Ok(QueueAnswerResult::Done {})) {
        assert_eq!(final_state, RunState::Stopped {});
        assert_eq!(phases_ran, ["make"]);
    } else {
        assert_ne!(final_state, RunState::Stopped {});
        assert_eq!(phases_ran, ["make", "verify"]);
    }
}

fn plan_run_with_keep(
    root: &TempRoot,
    keep: &str,
    workflow_name: &str,
    workflows: &str,
) -> (Fixture, String, String, String, String, super::common::Bundle) {
    use collide_core::owner::TaskListParams;
    use collide_core::owner::TaskListResult;
    let built = super::common::bundle("holds-qkeep-packs");
    let setup = Setup {
        bundle: Some(built.0.clone()),
        ..node_setup()
    };
    let (mut fx, board, _scratch) = quick_in(Fixture::new(
        &report_with(root, &[write_file("made.txt", "ok\n")]),
        setup,
    ));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let node_dir = std::env::split_paths(&path)
        .find(|dir| collide_host::os::program_in(dir, "node").is_some())
        .expect("node is on the PATH");
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(node_dir.join("node"), fx.root.join("bin/node"));
    #[cfg(not(unix))]
    let _ = std::fs::copy(node_dir.join("node"), fx.root.join("bin/node"));

    let epic_dir = fx.repo.join(".collide/planning/epics/ep-001-aa-alpha");
    std::fs::create_dir_all(epic_dir.join("tasks")).unwrap();
    std::fs::write(
        epic_dir.join("epic.md"),
        "---\nid: ep-001-aa\nkind: epic\nstatus: active\ntitle: \"Alpha\"\nowners: []\nlinks: []\n---\n",
    )
    .unwrap();
    let task_rel = ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-first.md";
    std::fs::write(
        fx.repo.join(task_rel),
        "---\nid: ts-0001-aa\nkind: task\nstatus: ready\ntitle: \"First plan task\"\nowners: []\nlinks: []\n---\n\n## Goal\nShip it.\n",
    )
    .unwrap();
    std::fs::write(
        fx.repo.join(".collide/config.yaml"),
        format!("questions:\n  keep:\n    plan: {keep}\n"),
    )
    .unwrap();
    let pack = fx.repo.join(".collide/packs/mine");
    std::fs::create_dir_all(&pack).unwrap();
    std::fs::write(
        pack.join("next.js"),
        answers_with("{ status: 'ok', outputs: { token: 'unsure' } }"),
    )
    .unwrap();
    own_pack(&fx, workflows);
    trust_the_line(&mut fx, &board);
    let key = "plan:ts-0001-aa".to_string();
    wait_until("plan source indexes task", Duration::from_secs(30), || {
        let list: TaskListResult = call(
            &mut fx,
            "task.list",
            &TaskListParams {
                board: board.clone(),
                view: None,
                ready: false,
                kind: None,
                checkout: None,
                filter: None,
                limit: None,
                cursor: None,
            },
        );
        list.tasks.iter().any(|t| t.key == key)
    });
    let params = start_params(&board, &[&key], Some(&format!("mine/{workflow_name}")));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("refused: {:?}", start(&mut fx, &params));
    };
    (fx, board, key, task_rel.to_string(), run, built)
}

fn qu_items(fx: &mut Fixture, board: &str) -> Vec<collide_core::provider::Task> {
    let list: collide_core::owner::TaskListResult = call(
        fx,
        "task.list",
        &collide_core::owner::TaskListParams {
            board: board.to_string(),
            view: None,
            ready: false,
            kind: None,
            checkout: None,
            filter: None,
            limit: None,
            cursor: None,
        },
    );
    list.tasks
        .into_iter()
        .filter(|t| t.id.starts_with("qu-"))
        .collect()
}

fn assert_exported_once(
    fx: &mut Fixture,
    board: &str,
    task_rel: &str,
    keep: &str,
    question_text: &str,
    expected_answer: &str,
) {
    if keep == "notes" {
        let md = std::fs::read_to_string(fx.repo.join(task_rel)).unwrap();
        let hits = md.matches(question_text).count();
        assert_eq!(hits, 1, "expected exactly 1 note for {question_text:?}, got {hits}:\n{md}");
        assert!(md.contains(expected_answer), "expected answer {expected_answer:?} in:\n{md}");
        assert!(
            !md.contains("unanswered"),
            "must not export as unanswered:\n{md}"
        );
    } else {
        let qus = qu_items(fx, board);
        assert_eq!(qus.len(), 1, "expected exactly 1 qu- item: {qus:?}");
        assert_eq!(qus[0].state.status, "resolved", "qus: {qus:?}");
    }
}

#[test]
fn human_phase_end_token_exports_once_with_answer_for_notes_and_items() {
    for keep in ["notes", "items"] {
        let root = TempRoot::new();
        let (mut fx, board, key, task_rel, run, _built) =
            plan_run_with_keep(&root, keep, "approve", APPROVE);
        let item = wait_item(&mut fx, &run, QueueKind::HumanPhase);

        // Invalid token is refused and must not leave a bogus answer stored.
        let refused = answer(&mut fx, &item, token("maybe"));
        assert!(matches!(refused, QueueAnswerResult::Refused { .. }), "{refused:?}");
        let mid = task_get(&mut fx, &board, &key);
        assert_eq!(mid.questions.len(), 1);
        assert_eq!(mid.questions[0].answer, None, "refused answer must be cleared");

        // Reject routes directly to `{ end: rejected }`.
        assert_eq!(
            answer(&mut fx, &item, token("reject")),
            QueueAnswerResult::Done {}
        );
        wait_end(&mut fx, &run);
        assert_exported_once(&mut fx, &board, &task_rel, keep, "Is it right?", "reject");
    }
}

#[test]
fn stop_on_human_phase_exports_once_with_stop_answer_for_notes_and_items() {
    for keep in ["notes", "items"] {
        let root = TempRoot::new();
        let (mut fx, board, _key, task_rel, run, _built) =
            plan_run_with_keep(&root, keep, "approve", APPROVE);
        let item = wait_item(&mut fx, &run, QueueKind::HumanPhase);
        assert_eq!(
            answer(&mut fx, &item, QueueAnswer::Stop {}),
            QueueAnswerResult::Done {}
        );
        wait_until("run stops", Duration::from_secs(30), || {
            matches!(run_get(&mut fx, &run).summary.state, RunState::Stopped {})
        });
        assert_exported_once(&mut fx, &board, &task_rel, keep, "Is it right?", "stop");
    }
}

#[test]
fn dismiss_ask_acceptance_exports_once_with_dismiss_answer_for_notes_and_items() {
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
    for keep in ["notes", "items"] {
        let root = TempRoot::new();
        let built = super::common::bundle("holds-qkeep-dismiss-packs");
        let setup = Setup {
            bundle: Some(built.0.clone()),
            ..node_setup()
        };
        let (mut fx, board, _scratch) = quick_in(Fixture::new(
            &report_with(&root, &[write_file("made.txt", "ok\n")]),
            setup,
        ));
        let path = std::env::var_os("PATH").unwrap_or_default();
        let node_dir = std::env::split_paths(&path)
            .find(|dir| collide_host::os::program_in(dir, "node").is_some())
            .expect("node is on the PATH");
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(node_dir.join("node"), fx.root.join("bin/node"));
        #[cfg(not(unix))]
        let _ = std::fs::copy(node_dir.join("node"), fx.root.join("bin/node"));

        let epic_dir = fx.repo.join(".collide/planning/epics/ep-001-aa-alpha");
        std::fs::create_dir_all(epic_dir.join("tasks")).unwrap();
        std::fs::write(
            epic_dir.join("epic.md"),
            "---\nid: ep-001-aa\nkind: epic\nstatus: active\ntitle: \"Alpha\"\nowners: []\nlinks: []\n---\n",
        )
        .unwrap();
        let task_rel = ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-first.md";
        std::fs::write(
            fx.repo.join(task_rel),
            "---\nid: ts-0001-aa\nkind: task\nstatus: ready\ntitle: \"First plan task\"\nowners: []\nlinks: []\n---\n\n## Goal\nShip it.\n",
        )
        .unwrap();
        std::fs::write(
            fx.repo.join(".collide/config.yaml"),
            format!("questions:\n  keep:\n    plan: {keep}\n"),
        )
        .unwrap();
        let agents = fx.repo.join(".collide/packs/mine/agents");
        std::fs::create_dir_all(&agents).unwrap();
        std::fs::write(
            agents.join("reviewer.md"),
            "---\nname: reviewer\ndescription: test role\n---\nFollow instructions.\n",
        )
        .unwrap();
        own_pack(&fx, REV);
        trust_the_line(&mut fx, &board);
        let key = "plan:ts-0001-aa".to_string();
        wait_until("plan source indexes task", Duration::from_secs(30), || {
            let list: collide_core::owner::TaskListResult = call(
                &mut fx,
                "task.list",
                &collide_core::owner::TaskListParams {
                    board: board.clone(),
                    view: None,
                    ready: false,
                    kind: None,
                    checkout: None,
                    filter: None,
                    limit: None,
                    cursor: None,
                },
            );
            list.tasks.iter().any(|t| t.key == key)
        });
        let params = start_params(&board, &[&key], Some("mine/rev_accept"));
        let RunStartResult::Started { run } = start(&mut fx, &params) else {
            panic!("refused: {:?}", start(&mut fx, &params));
        };

        let _item = wait_item(&mut fx, &run, QueueKind::AskHuman);
        fx.stop_daemon();
        let store = collide_host::store::Store::open(&fx.paths().store_dir).unwrap();
        let contexts = store.run_contexts().unwrap();
        let (_, ctx_json) = contexts.iter().find(|(of, _)| of == &run).unwrap();
        let mut ctx: serde_json::Value = serde_json::from_str(ctx_json).unwrap();
        ctx["ask_token"] = json!("ask_acceptance");
        store.set_run_context(&run, &ctx.to_string()).unwrap();
        drop(store);
        fx.start_daemon_with(Setup {
            bundle: Some(built.0.clone()),
            ..node_setup()
        });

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
        assert_exported_once(&mut fx, &board, task_rel, keep, &item.title, "dismiss");
    }
}
