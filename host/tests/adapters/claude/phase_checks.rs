//! Phase-end gates, named point bindings, `readOnly`, `protectedPaths` (`at: phase-end`), and agent config edit flags
//! (ts-0368-qu; 0.3, 0.5, 0.9).

use super::common::{TempRoot, wait_until};
use super::file_run::{Fixture, Setup, git};
use super::quick_run::{
    call, own_pack, quick_in, report_with, run_get, start, start_params, trust_the_line,
    wait_ended, wait_item, write_file,
};
use collide_core::events::EventBody;
use collide_core::hook::HookStatus;
use collide_core::owner::{
    AnswerKind, PhaseSummary, QueueAnswer, QueueAnswerParams, QueueAnswerResult, QueueItem,
    QueueKind, RunStartResult,
};
use collide_core::points::Point;
use collide_core::state::RunState;
use collide_host::store::Store;
use serde_json::{Value, json};
use std::fs;
use std::time::Duration;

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

fn answers_with(result_expr: &str) -> String {
    format!(
        "import fs from 'node:fs';\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({result_expr}));\n"
    )
}

fn gate_verdicts(fx: &Fixture, run: &str) -> Vec<(String, HookStatus, Option<String>, Option<Point>, String)> {
    let store = Store::open(&fx.paths().store_dir).unwrap();
    store
        .events_since(0)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event.body {
            EventBody::GateVerdict {
                gate,
                status,
                run: Some(event_run),
                phase,
                point,
                message,
                ..
            } if event_run == run => Some((gate, status, phase, point, message)),
            _ => None,
        })
        .collect()
}

fn phases(fx: &mut Fixture, run: &str) -> Vec<PhaseSummary> {
    run_get(fx, run).summary.phases
}

fn wait_final(fx: &mut Fixture, run: &str) -> RunState {
    let mut state = RunState::Running {};
    wait_until("the run to finish", Duration::from_secs(30), || {
        state = run_get(fx, run).summary.state;
        matches!(
            state,
            RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
        )
    });
    state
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

fn start_pack(
    root: &TempRoot,
    steps: &[Value],
    workflow_name: &str,
    pack_body: &str,
    scripts: &[(&str, String)],
    setup_repo: impl FnOnce(&std::path::Path),
) -> (Fixture, String, String, String) {
    let (mut fx, board, key) = quick_in(Fixture::new(&report_with(root, steps), node_setup()));
    setup_repo(&fx.repo);
    let pack = fx.repo.join(".collide/packs/mine");
    fs::create_dir_all(&pack).unwrap();
    for (name, body) in scripts {
        fs::write(pack.join(name), body).unwrap();
    }
    own_pack(&fx, pack_body);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some(&format!("mine/{workflow_name}")));
    let RunStartResult::Started { run } = start(&mut fx, &params) else {
        panic!("expected run to start");
    };
    (fx, board, key, run)
}

// ---- gates at phase end & named points ----------------------------------------------------------------------------

#[test]
fn gates_run_twice_at_phase_end_and_at_named_points_with_separate_entries() {
    let root = TempRoot::new();
    let seen_tasks = root.join("seen-tasks.jsonl");
    let seen_path = serde_json::to_string(&seen_tasks).unwrap();
    let pack = "  gated:
    phases:
      make: { role: collide/builder, prompt: make, gates: [check, check], then: verify }
      verify: { role: collide/builder, prompt: verify }
gates:
  check: { script: check.js }
  pre: { script: pre.js }
bindings:
  - { point: phase.before_start, gate: pre }
  - { point: phase.after_end, script: post.js }
";
    let check_script = format!(
        "import fs from 'node:fs';\n\
         const input = JSON.parse(fs.readFileSync(0, 'utf8'));\n\
         fs.appendFileSync({seen_path}, JSON.stringify(input.tasks.map(t => t.key)) + '\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let (mut fx, _board, key, run) = start_pack(
        &root,
        &[write_file("a.txt", "ok\n")],
        "gated",
        pack,
        &[
            ("check.js", check_script),
            ("pre.js", answers_with("{ status: 'ok' }")),
            ("post.js", answers_with("{ status: 'ok' }")),
        ],
        |_| {},
    );

    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));
    assert_eq!(
        phases(&mut fx, &run)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["make", "verify"]
    );

    let verdicts = gate_verdicts(&fx, &run);
    let phase_gates: Vec<_> = verdicts
        .iter()
        .filter(|(gate, _, _, point, _)| gate == "check" && point.is_none())
        .collect();
    assert_eq!(phase_gates.len(), 2, "all verdicts: {verdicts:?}");
    assert!(phase_gates.iter().all(|(_, s, _, _, _)| *s == HookStatus::Ok));

    let before_starts: Vec<_> = verdicts
        .iter()
        .filter(|(_, _, _, point, _)| *point == Some(Point::PhaseBeforeStart))
        .collect();
    assert_eq!(before_starts.len(), 2, "all verdicts: {verdicts:?}");

    let after_ends: Vec<_> = verdicts
        .iter()
        .filter(|(_, _, _, point, _)| *point == Some(Point::PhaseAfterEnd))
        .collect();
    assert_eq!(after_ends.len(), 2, "all verdicts: {verdicts:?}");

    let task_lines: Vec<String> = fs::read_to_string(&seen_tasks)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(task_lines.len(), 2);
    assert_eq!(task_lines[0], serde_json::to_string(&[&key]).unwrap());
    assert_eq!(task_lines[1], serde_json::to_string(&[&key]).unwrap());
}

#[test]
fn a_failing_gate_and_a_refusing_after_end_hook_fail_the_phase_and_record_verdicts() {
    let root = TempRoot::new();
    let fail_gate_pack = "  gated:
    phases:
      make: { role: collide/builder, prompt: make, gates: [check], then: verify }
      verify: { role: collide/builder, prompt: verify }
gates:
  check: { script: check.js }
";
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[write_file("a.txt", "ok\n")],
        "gated",
        fail_gate_pack,
        &[(
            "check.js",
            answers_with("{ status: 'fail', message: 'tests red' }"),
        )],
        |_| {},
    );
    assert_eq!(wait_final(&mut fx, &run), RunState::Failed {});
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    assert!(review.title.contains("tests red"), "{}", review.title);
    assert!(!review.answers.contains(&AnswerKind::Accept));
    let verdicts = gate_verdicts(&fx, &run);
    assert!(
        verdicts
            .iter()
            .any(|(g, s, _, p, m)| g == "check" && *s == HookStatus::Fail && p.is_none() && m == "tests red"),
        "verdicts: {verdicts:?}"
    );

    let root2 = TempRoot::new();
    let refuse_after_pack = "  refused:
    phases:
      make: { role: collide/builder, prompt: make, then: verify }
      verify: { role: collide/builder, prompt: verify }
bindings:
  - { point: phase.after_end, script: post.js }
";
    let (mut fx2, _, _, run2) = start_pack(
        &root2,
        &[write_file("a.txt", "ok\n")],
        "refused",
        refuse_after_pack,
        &[(
            "post.js",
            answers_with("{ status: 'refused', message: 'policy blocked' }"),
        )],
        |_| {},
    );
    assert_eq!(wait_final(&mut fx2, &run2), RunState::Failed {});
    let review2 = wait_item(&mut fx2, &run2, QueueKind::Review);
    assert!(
        review2.title.contains("policy blocked"),
        "{}",
        review2.title
    );
    let verdicts2 = gate_verdicts(&fx2, &run2);
    assert!(
        verdicts2.iter().any(|(_, s, _, p, m)| {
            *s == HookStatus::Refused
                && *p == Some(Point::PhaseAfterEnd)
                && m == "policy blocked"
        }),
        "verdicts2: {verdicts2:?}"
    );
}

// ---- readOnly -----------------------------------------------------------------------------------------------------

const READ_ONLY_PACK: &str = "  ro:
    phases:
      inspect: { role: reviewer, prompt: inspect, then: next }
      next: { role: collide/builder, prompt: next }
roles:
  reviewer: { agent: claude, readOnly: true }
";

#[test]
fn read_only_phase_passes_when_only_ignored_files_change() {
    let root = TempRoot::new();
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[write_file("ignored.log", "build output\n")],
        "ro",
        READ_ONLY_PACK,
        &[],
        |repo| {
            fs::write(repo.join(".gitignore"), "ignored.log\n").unwrap();
            fs::write(repo.join("tracked.txt"), "before\n").unwrap();
            git(repo, &["add", "."]);
            git(repo, &["commit", "-q", "-m", "init tracked and gitignore"]);
        },
    );
    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));
    assert_eq!(
        phases(&mut fx, &run)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["inspect", "next"]
    );
}

#[test]
fn read_only_phase_fails_and_names_changed_tracked_untracked_and_head() {
    let root = TempRoot::new();
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[
            write_file("tracked.txt", "after\n"),
            write_file("extra.txt", "new\n"),
        ],
        "ro",
        READ_ONLY_PACK,
        &[],
        |repo| {
            fs::write(repo.join("tracked.txt"), "before\n").unwrap();
            git(repo, &["add", "."]);
            git(repo, &["commit", "-q", "-m", "init tracked"]);
        },
    );
    assert_eq!(wait_final(&mut fx, &run), RunState::Failed {});
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    assert!(review.title.contains("tracked.txt"), "{}", review.title);
    assert!(review.title.contains("extra.txt"), "{}", review.title);
    assert!(!review.answers.contains(&AnswerKind::Accept));
    assert_eq!(
        phases(&mut fx, &run)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["inspect"]
    );

    let root2 = TempRoot::new();
    let (mut fx2, _, _, run2) = start_pack(
        &root2,
        &[
            write_file("c.txt", "committed\n"),
            json!({ "git_commit": "moved head" }),
        ],
        "ro",
        READ_ONLY_PACK,
        &[],
        |_| {},
    );
    assert_eq!(wait_final(&mut fx2, &run2), RunState::Failed {});
    let review2 = wait_item(&mut fx2, &run2, QueueKind::Review);
    assert!(review2.title.contains("HEAD"), "{}", review2.title);
}

// ---- protectedPaths with at: phase-end ----------------------------------------------------------------------------

const PROTECTED_PACK: &str = "  prot:
    phases:
      make: { role: collide/builder, prompt: make, then: verify }
      verify: { role: collide/builder, prompt: verify }
protectedPaths: { paths: ['protected/**'], at: phase-end }
";

#[test]
fn protected_paths_at_phase_end_allows_unrelated_and_fails_naming_files() {
    let root = TempRoot::new();
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[write_file("src/ok.txt", "fine\n")],
        "prot",
        PROTECTED_PACK,
        &[],
        |repo| {
            fs::create_dir_all(repo.join("protected")).unwrap();
            fs::write(repo.join("protected/secret.txt"), "original\n").unwrap();
            git(repo, &["add", "."]);
            git(repo, &["commit", "-q", "-m", "add protected"]);
        },
    );
    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));
    assert_eq!(
        phases(&mut fx, &run)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["make", "verify"]
    );

    let root2 = TempRoot::new();
    let (mut fx2, _, _, run2) = start_pack(
        &root2,
        &[
            write_file("protected/secret.txt", "tampered\n"),
            write_file("protected/new.txt", "added\n"),
        ],
        "prot",
        PROTECTED_PACK,
        &[],
        |repo| {
            fs::create_dir_all(repo.join("protected")).unwrap();
            fs::write(repo.join("protected/secret.txt"), "original\n").unwrap();
            git(repo, &["add", "."]);
            git(repo, &["commit", "-q", "-m", "add protected"]);
        },
    );
    assert_eq!(wait_final(&mut fx2, &run2), RunState::Failed {});
    let review = wait_item(&mut fx2, &run2, QueueKind::Review);
    assert!(
        review.title.contains("protected/secret.txt"),
        "{}",
        review.title
    );
    assert!(
        review.title.contains("protected/new.txt"),
        "{}",
        review.title
    );
    assert!(!review.answers.contains(&AnswerKind::Accept));
    assert_eq!(
        phases(&mut fx2, &run2)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["make"]
    );
}

// ---- agent config edit flag & integrate acknowledgement -----------------------------------------------------------

const TWO_PHASE_PACK: &str = "  two:
    phases:
      make: { role: collide/builder, prompt: make, then: verify }
      verify: { role: collide/builder, prompt: verify }
";

#[test]
fn editing_agent_config_flags_run_lets_next_phase_run_and_holds_integrate_until_acknowledged() {
    let root = TempRoot::new();
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[
            write_file(".claude/settings.json", "{\"permissions\":{}}\n"),
            json!({ "git": ["add", "-A"] }),
            json!({ "git": ["commit", "-q", "-m", "edit agent config"] }),
        ],
        "two",
        TWO_PHASE_PACK,
        &[],
        |_| {},
    );

    // Phase 2 runs automatically without waiting.
    let state = wait_final(&mut fx, &run);
    assert!(matches!(state, RunState::Ended { .. }), "{state:?}");
    wait_ended(&mut fx, &run);
    assert_eq!(
        phases(&mut fx, &run)
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["make", "verify"]
    );
    assert_eq!(
        run_get(&mut fx, &run).summary.config_edits,
        vec![".claude/settings.json".to_string()]
    );

    let ack = wait_item(&mut fx, &run, QueueKind::Acknowledge);
    let review = wait_item(&mut fx, &run, QueueKind::Review);

    // Integrate refuses before acknowledgement.
    match answer(&mut fx, &review, QueueAnswer::Accept {}) {
        QueueAnswerResult::Refused { message } => {
            assert!(message.contains(".claude/settings.json"), "{message}");
        }
        other => panic!("expected refused integrate before ack, got {other:?}"),
    }

    // Acknowledge clears the hold, and integrate merges cleanly.
    assert_eq!(
        answer(&mut fx, &ack, QueueAnswer::Acknowledge {}),
        QueueAnswerResult::Done {}
    );
    match answer(&mut fx, &review, QueueAnswer::Accept {}) {
        QueueAnswerResult::Merged { .. } => {}
        other => panic!("expected merged integrate after ack, got {other:?}"),
    }
}

#[test]
fn clean_range_without_agent_config_edits_integrates_without_acknowledgement() {
    let root = TempRoot::new();
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[
            write_file("src/ok.txt", "clean\n"),
            json!({ "git": ["add", "-A"] }),
            json!({ "git": ["commit", "-q", "-m", "normal change"] }),
        ],
        "two",
        TWO_PHASE_PACK,
        &[],
        |_| {},
    );

    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));
    assert!(run_get(&mut fx, &run).summary.config_edits.is_empty());
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    match answer(&mut fx, &review, QueueAnswer::Accept {}) {
        QueueAnswerResult::Merged { .. } => {}
        other => panic!("expected merged integrate, got {other:?}"),
    }
}
