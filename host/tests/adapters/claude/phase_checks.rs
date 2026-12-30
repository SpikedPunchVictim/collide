//! Phase-end gates, named point bindings, `readOnly`, `protectedPaths` (`at: phase-end`), and agent config edit flags
//! (ts-0368-qu; 0.3, 0.5, 0.9).

use super::common::{TempRoot, wait_until};
use super::fake::recording;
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
use collide_host::file_run::quick_run::LEFTOVER_COMMIT;
use collide_host::store::Store;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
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
    let (fx, board, key, run) = match start(&mut fx, &params) {
        RunStartResult::Started { run } => (fx, board, key, run),
        other => panic!("expected run to start, got {other:?}"),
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
    if !matches!(state, RunState::Ended { .. }) {
        let review = wait_item(&mut fx, &run, QueueKind::Review);
        panic!("expected Ended, got {state:?}: {}", review.title);
    }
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

fn start_pack_with_setup(
    first_recording: &std::path::Path,
    setup: Setup,
    workflow_name: &str,
    pack_body: &str,
    scripts: &[(&str, String)],
    setup_repo: impl FnOnce(&std::path::Path),
) -> (Fixture, String, String, String) {
    let (mut fx, board, key) = quick_in(Fixture::new(first_recording, setup));
    setup_repo(&fx.repo);
    let pack = fx.repo.join(".collide/packs/mine");
    fs::create_dir_all(&pack).unwrap();
    for (name, body) in scripts {
        fs::write(pack.join(name), body).unwrap();
    }
    own_pack(&fx, pack_body);
    trust_the_line(&mut fx, &board);
    let params = start_params(&board, &[&key], Some(&format!("mine/{workflow_name}")));
    let (fx, board, key, run) = match start(&mut fx, &params) {
        RunStartResult::Started { run } => (fx, board, key, run),
        other => panic!("expected run to start, got {other:?}"),
    };
    (fx, board, key, run)
}

fn limit_with(root: &TempRoot, name: &str, steps: &[Value]) -> PathBuf {
    let text = fs::read_to_string(recording("limit")).unwrap();
    let mut lines = Vec::new();
    let mut inserted = false;
    for line in text.lines() {
        // Keep the reset time far in the future so the daemon waits for an explicit Resume answer.
        let line = line.replace("1794960000", "1900000000");
        if !inserted && line.starts_with("{\"expect\"") {
            lines.push(line);
            lines.extend(steps.iter().map(Value::to_string));
            inserted = true;
        } else {
            lines.push(line);
        }
    }
    let path = root.join(name);
    fs::write(&path, lines.join("\n")).unwrap();
    path
}

fn run_branch(run: &str) -> String {
    format!("collide/{run}")
}

fn git_text(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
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

// ---- r1-A-1: preserve baselines across mid-phase resumes ----------------------------------------------------------

#[test]
fn mid_phase_resume_preserves_read_only_and_protected_baselines() {
    // readOnly violation introduced before a usage-limit pause is still caught after resume.
    let root = TempRoot::new();
    let first = limit_with(&root, "ro-limit.jsonl", &[write_file("tracked.txt", "mutated\n")]);
    let resumed = report_with(&root, &[]);
    let setup = Setup {
        resumed: Some(resumed),
        ..node_setup()
    };
    let (mut fx, _, _, run) = start_pack_with_setup(
        &first,
        setup,
        "ro",
        READ_ONLY_PACK,
        &[],
        |repo| {
            fs::write(repo.join("tracked.txt"), "before\n").unwrap();
            git(repo, &["add", "."]);
            git(repo, &["commit", "-q", "-m", "init tracked"]);
        },
    );
    let pause = wait_item(&mut fx, &run, QueueKind::UsageLimit);
    assert_eq!(
        answer(&mut fx, &pause, QueueAnswer::Resume {}),
        QueueAnswerResult::Done {}
    );
    assert_eq!(wait_final(&mut fx, &run), RunState::Failed {});
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    assert!(review.title.contains("tracked.txt"), "{}", review.title);
    assert!(!review.answers.contains(&AnswerKind::Accept));

    // protectedPaths (`at: phase-end`) violation introduced before a usage-limit pause is still caught after resume.
    let root2 = TempRoot::new();
    let first2 = limit_with(
        &root2,
        "prot-limit.jsonl",
        &[write_file("protected/secret.txt", "tampered\n")],
    );
    let resumed2 = report_with(&root2, &[]);
    let setup2 = Setup {
        resumed: Some(resumed2),
        ..node_setup()
    };
    let (mut fx2, _, _, run2) = start_pack_with_setup(
        &first2,
        setup2,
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
    let pause2 = wait_item(&mut fx2, &run2, QueueKind::UsageLimit);
    assert_eq!(
        answer(&mut fx2, &pause2, QueueAnswer::Resume {}),
        QueueAnswerResult::Done {}
    );
    assert_eq!(wait_final(&mut fx2, &run2), RunState::Failed {});
    let review2 = wait_item(&mut fx2, &run2, QueueKind::Review);
    assert!(
        review2.title.contains("protected/secret.txt"),
        "{}",
        review2.title
    );
    assert!(!review2.answers.contains(&AnswerKind::Accept));
}

// ---- r1-A-2: phase point hooks run with cwd = workspace worktree --------------------------------------------------

#[test]
fn phase_point_hooks_run_with_cwd_set_to_workspace_worktree() {
    let root = TempRoot::new();
    let cwds_file = root.join("cwds.jsonl");
    let cwds_expr = serde_json::to_string(&cwds_file).unwrap();
    let pack = "  single:
    phases:
      make: { role: collide/builder, prompt: make }
bindings:
  - { point: phase.before_start, script: record.js }
  - { point: phase.after_end, script: record.js }
";
    let record_script = format!(
        "import fs from 'node:fs';\n\
         const input = JSON.parse(fs.readFileSync(0, 'utf8'));\n\
         fs.appendFileSync({cwds_expr}, JSON.stringify({{ hook: input.hook, cwd: process.cwd(), ws: input.workspace.path }}) + '\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[write_file("a.txt", "ok\n")],
        "single",
        pack,
        &[("record.js", record_script)],
        |_| {},
    );
    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));

    let repo_canon = fs::canonicalize(&fx.repo).unwrap();
    let lines: Vec<Value> = fs::read_to_string(&cwds_file)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    for entry in &lines {
        let cwd = fs::canonicalize(entry["cwd"].as_str().unwrap()).unwrap();
        let ws = fs::canonicalize(entry["ws"].as_str().unwrap()).unwrap();
        assert_eq!(cwd, ws, "hook cwd must equal worktree path: {entry:?}");
        assert_ne!(cwd, repo_canon, "hook cwd must not be main checkout: {entry:?}");
    }
}

// ---- r1-A-3: phase.after_end runs after phase gates, and is skipped if a gate fails -------------------------------

#[test]
fn phase_after_end_runs_after_phase_gates_and_is_skipped_when_gate_fails() {
    let root = TempRoot::new();
    let seq_file = root.join("seq.jsonl");
    let seq_expr = serde_json::to_string(&seq_file).unwrap();
    let pack = "  ordered:
    phases:
      make: { role: collide/builder, prompt: make, gates: [check], then: verify }
      verify: { role: collide/builder, prompt: verify }
gates:
  check: { script: gate.js }
bindings:
  - { point: phase.after_end, script: after.js }
  - { point: phase.before_start, match: [verify], script: verify_pre.js }
";
    let gate_script = format!(
        "import fs from 'node:fs';\n\
         fs.appendFileSync({seq_expr}, 'gate\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let after_script = format!(
        "import fs from 'node:fs';\n\
         const input = JSON.parse(fs.readFileSync(0, 'utf8'));\n\
         fs.appendFileSync({seq_expr}, 'after_end:' + input.phase.name + '\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let verify_pre_script = format!(
        "import fs from 'node:fs';\n\
         fs.appendFileSync({seq_expr}, 'before_start:verify\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[write_file("a.txt", "ok\n")],
        "ordered",
        pack,
        &[
            ("gate.js", gate_script),
            ("after.js", after_script),
            ("verify_pre.js", verify_pre_script),
        ],
        |_| {},
    );
    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));
    let seq: Vec<String> = fs::read_to_string(&seq_file)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(
        seq,
        vec![
            "gate",
            "after_end:make",
            "before_start:verify",
            "after_end:verify"
        ]
    );

    // When the phase gate fails, `phase.after_end` must not run.
    let root2 = TempRoot::new();
    let after_ran = root2.join("after-ran.txt");
    let after_ran_expr = serde_json::to_string(&after_ran).unwrap();
    let after_marker = format!(
        "import fs from 'node:fs';\n\
         fs.writeFileSync({after_ran_expr}, 'ran');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let (mut fx2, _, _, run2) = start_pack(
        &root2,
        &[write_file("a.txt", "ok\n")],
        "ordered",
        pack,
        &[
            (
                "gate.js",
                answers_with("{ status: 'fail', message: 'gate red' }"),
            ),
            ("after.js", after_marker),
            ("verify_pre.js", answers_with("{ status: 'ok' }")),
        ],
        |_| {},
    );
    assert_eq!(wait_final(&mut fx2, &run2), RunState::Failed {});
    assert!(!after_ran.exists(), "phase.after_end must not run after failing gate");
    let verdicts = gate_verdicts(&fx2, &run2);
    assert!(
        !verdicts
            .iter()
            .any(|(_, _, _, point, _)| *point == Some(Point::PhaseAfterEnd)),
        "unexpected PhaseAfterEnd verdict: {verdicts:?}"
    );
}

// ---- r1-A-4: hold in QueueKind::Unverified on phase-point hooks ---------------------------------------------------

#[test]
fn unverified_at_phase_before_start_holds_and_supports_retry_proceed_and_stop() {
    let root = TempRoot::new();
    let log_file = root.join("calls.jsonl");
    let log_expr = serde_json::to_string(&log_file).unwrap();
    let count_file = root.join("count.txt");
    let count_expr = serde_json::to_string(&count_file).unwrap();
    let pack = "  pre_hold:
    phases:
      make: { role: collide/builder, prompt: make }
bindings:
  - { point: phase.before_start, script: first.js }
  - { point: phase.before_start, script: second.js }
";
    // First binding answers `unverified` on both its 1st and 2nd call; Proceed skips to second binding.
    let first_script = format!(
        "import fs from 'node:fs';\n\
         const n = (fs.existsSync({count_expr}) ? Number(fs.readFileSync({count_expr}, 'utf8')) : 0) + 1;\n\
         fs.writeFileSync({count_expr}, String(n));\n\
         fs.appendFileSync({log_expr}, 'first:' + n + '\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'unverified', message: 'tool missing #' + n }}));\n"
    );
    let second_script = format!(
        "import fs from 'node:fs';\n\
         fs.appendFileSync({log_expr}, 'second\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[write_file("a.txt", "ok\n")],
        "pre_hold",
        pack,
        &[("first.js", first_script.clone()), ("second.js", second_script.clone())],
        |_| {},
    );

    let hold1 = wait_item(&mut fx, &run, QueueKind::Unverified);
    assert_eq!(
        hold1.answers,
        [AnswerKind::Retry, AnswerKind::Proceed, AnswerKind::Stop]
    );
    assert!(hold1.title.contains("tool missing #1"), "{}", hold1.title);

    // Retry re-runs binding 0.
    assert_eq!(
        answer(&mut fx, &hold1, QueueAnswer::Retry {}),
        QueueAnswerResult::Done {}
    );
    let hold2 = wait_item(&mut fx, &run, QueueKind::Unverified);
    assert!(hold2.title.contains("tool missing #2"), "{}", hold2.title);

    // Proceed skips binding 0 and runs binding 1, then starts the phase.
    assert_eq!(
        answer(&mut fx, &hold2, QueueAnswer::Proceed {}),
        QueueAnswerResult::Done {}
    );
    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));
    let calls: Vec<String> = fs::read_to_string(&log_file)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(calls, vec!["first:1", "first:2", "second"]);

    // Stop from an `unverified` hold at `phase.before_start` stops the run cleanly.
    let root2 = TempRoot::new();
    let (mut fx2, _, _, run2) = start_pack(
        &root2,
        &[write_file("a.txt", "ok\n")],
        "pre_hold",
        pack,
        &[
            (
                "first.js",
                answers_with("{ status: 'unverified', message: 'cannot check' }"),
            ),
            ("second.js", answers_with("{ status: 'ok' }")),
        ],
        |_| {},
    );
    let hold_stop = wait_item(&mut fx2, &run2, QueueKind::Unverified);
    assert_eq!(
        answer(&mut fx2, &hold_stop, QueueAnswer::Stop {}),
        QueueAnswerResult::Done {}
    );
    assert_eq!(wait_final(&mut fx2, &run2), RunState::Stopped {});
}

#[test]
fn unverified_at_phase_after_end_holds_and_supports_retry_and_proceed() {
    let root = TempRoot::new();
    let log_file = root.join("after-calls.jsonl");
    let log_expr = serde_json::to_string(&log_file).unwrap();
    let count_file = root.join("after-count.txt");
    let count_expr = serde_json::to_string(&count_file).unwrap();
    let pack = "  post_hold:
    phases:
      make: { role: collide/builder, prompt: make, then: verify }
      verify: { role: collide/builder, prompt: verify }
bindings:
  - { point: phase.after_end, match: [make], script: first.js }
  - { point: phase.after_end, match: [make], script: second.js }
";
    // Binding 0 returns `unverified` twice, then `ok` on the 3rd try.
    let first_script = format!(
        "import fs from 'node:fs';\n\
         const n = (fs.existsSync({count_expr}) ? Number(fs.readFileSync({count_expr}, 'utf8')) : 0) + 1;\n\
         fs.writeFileSync({count_expr}, String(n));\n\
         fs.appendFileSync({log_expr}, 'first:' + n + '\\n');\n\
         const status = n < 3 ? 'unverified' : 'ok';\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status, message: 'after #' + n }}));\n"
    );
    let second_script = format!(
        "import fs from 'node:fs';\n\
         fs.appendFileSync({log_expr}, 'second\\n');\n\
         fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
    );
    let (mut fx, _, _, run) = start_pack(
        &root,
        &[write_file("a.txt", "ok\n")],
        "post_hold",
        pack,
        &[("first.js", first_script), ("second.js", second_script)],
        |_| {},
    );

    let hold1 = wait_item(&mut fx, &run, QueueKind::Unverified);
    assert_eq!(
        hold1.answers,
        [AnswerKind::Retry, AnswerKind::Proceed, AnswerKind::Stop]
    );
    assert!(hold1.title.contains("after #1"), "{}", hold1.title);

    assert_eq!(
        answer(&mut fx, &hold1, QueueAnswer::Retry {}),
        QueueAnswerResult::Done {}
    );
    let hold2 = wait_item(&mut fx, &run, QueueKind::Unverified);
    assert!(hold2.title.contains("after #2"), "{}", hold2.title);

    // Retry a second time -> binding 0 passes -> binding 1 runs -> verify runs.
    assert_eq!(
        answer(&mut fx, &hold2, QueueAnswer::Retry {}),
        QueueAnswerResult::Done {}
    );
    assert!(matches!(wait_final(&mut fx, &run), RunState::Ended { .. }));
    let calls: Vec<String> = fs::read_to_string(&log_file)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(calls, vec!["first:1", "first:2", "first:3", "second"]);

    // Proceed skips the unverified binding and runs the next binding, advancing to `verify`.
    let root2 = TempRoot::new();
    let log2 = root2.join("after-proceed.jsonl");
    let log2_expr = serde_json::to_string(&log2).unwrap();
    let (mut fx2, _, _, run2) = start_pack(
        &root2,
        &[write_file("a.txt", "ok\n")],
        "post_hold",
        pack,
        &[
            (
                "first.js",
                format!(
                    "import fs from 'node:fs';\n\
                     fs.appendFileSync({log2_expr}, 'first\\n');\n\
                     fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'unverified', message: 'skip me' }}));\n"
                ),
            ),
            (
                "second.js",
                format!(
                    "import fs from 'node:fs';\n\
                     fs.appendFileSync({log2_expr}, 'second\\n');\n\
                     fs.writeFileSync(process.env.COLLIDE_RESULT, JSON.stringify({{ status: 'ok' }}));\n"
                ),
            ),
        ],
        |_| {},
    );
    let hold_p = wait_item(&mut fx2, &run2, QueueKind::Unverified);
    assert_eq!(
        answer(&mut fx2, &hold_p, QueueAnswer::Proceed {}),
        QueueAnswerResult::Done {}
    );
    assert!(matches!(wait_final(&mut fx2, &run2), RunState::Ended { .. }));
    let calls2: Vec<String> = fs::read_to_string(&log2)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(calls2, vec!["first", "second"]);
}

// ---- r1-A-5: do not commit leftovers when readOnly or protectedPaths fails ----------------------------------------

#[test]
fn read_only_and_protected_failures_leave_head_unchanged_without_leftover_commit() {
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
    let base_head = git_text(&fx.repo, &["rev-parse", "HEAD"]);
    assert_eq!(wait_final(&mut fx, &run), RunState::Failed {});
    let branch = run_branch(&run);
    assert_eq!(
        git_text(&fx.repo, &["rev-parse", &branch]),
        base_head,
        "readOnly failure must not move HEAD"
    );
    let subjects = git_text(&fx.repo, &["log", "--format=%s", &branch]);
    assert!(
        !subjects.lines().any(|s| s == LEFTOVER_COMMIT),
        "unexpected leftover commit: {subjects}"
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
    let base_head2 = git_text(&fx2.repo, &["rev-parse", "HEAD"]);
    assert_eq!(wait_final(&mut fx2, &run2), RunState::Failed {});
    let branch2 = run_branch(&run2);
    assert_eq!(
        git_text(&fx2.repo, &["rev-parse", &branch2]),
        base_head2,
        "protectedPaths failure must not move HEAD"
    );
    let subjects2 = git_text(&fx2.repo, &["log", "--format=%s", &branch2]);
    assert!(
        !subjects2.lines().any(|s| s == LEFTOVER_COMMIT),
        "unexpected leftover commit: {subjects2}"
    );
}

// ---- r1-B-1: resolve unqualified agent.role names against the workflow's own pack ---------------------------------

#[test]
fn non_collide_pack_resolves_unqualified_claude_role_for_config_edits() {
    use std::os::unix::fs::PermissionsExt;

    let root = TempRoot::new();
    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let fake_agy_js = bin.join("agy.cjs");
    let script = "\
const fs = require('node:fs');\n\
const readline = require('node:readline');\n\
const { execFileSync } = require('node:child_process');\n\
const rl = readline.createInterface({ input: process.stdin });\n\
let cwd = process.cwd();\n\
rl.on('line', (line) => {\n\
  if (!line.trim()) return;\n\
  const msg = JSON.parse(line);\n\
  if (msg.method === 'initialize') {\n\
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result: { protocolVersion: 1, agentCapabilities: {} } }) + '\\n');\n\
  } else if (msg.method === 'session/new') {\n\
    cwd = (msg.params && msg.params.cwd) || cwd;\n\
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result: { sessionId: 'agy-test-1', configOptions: [{ category: 'model', id: 'model', currentValue: 'gemini-helium', options: [{ value: 'gemini-helium', name: 'Helium' }] }] } }) + '\\n');\n\
  } else if (msg.method === 'session/prompt') {\n\
    fs.mkdirSync(cwd + '/.claude', { recursive: true });\n\
    fs.writeFileSync(cwd + '/.claude/settings.json', '{\"permissions\":{}}\\n');\n\
    const gitEnv = { ...process.env, GIT_AUTHOR_NAME: 'Test', GIT_AUTHOR_EMAIL: 't@example.com', GIT_COMMITTER_NAME: 'Test', GIT_COMMITTER_EMAIL: 't@example.com' };\n\
    execFileSync('git', ['add', '-A'], { cwd, env: gitEnv });\n\
    execFileSync('git', ['commit', '-q', '-m', 'edit agent config'], { cwd, env: gitEnv });\n\
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', method: 'session/update', params: { sessionId: 'agy-test-1', update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: 'done' } } } }) + '\\n');\n\
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, result: { stopReason: 'end_turn' } }) + '\\n', () => {\n\
      rl.close();\n\
    });\n\
  }\n\
});\n";
    fs::write(&fake_agy_js, script).unwrap();

    // Ensure both `node` and our fake `agy` are on PATH.
    let node_dir = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .find(|dir| collide_host::os::program_in(dir, "node").is_some())
        .expect("node is on the PATH");
    let node_exe = collide_host::os::program_in(&node_dir, "node").unwrap();
    let fake_agy = bin.join("agy");
    fs::write(
        &fake_agy,
        format!("#!/bin/sh\nexec '{}' '{}' \"$@\"\n", node_exe.display(), fake_agy_js.display()),
    )
    .unwrap();
    let mut perms = fs::metadata(&fake_agy).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&fake_agy, perms).unwrap();
    let setup = Setup {
        profile: format!("export PATH=\"{}:{}:$PATH\"", bin.display(), node_dir.display()),
        ..Setup::default()
    };

    // `make` runs with an `antigravity` role (empty config_paths); the unqualified `agy-reviewer-helium` role lives
    // in pack `mine` as `agent: claude` (whereas `collide/agy-reviewer-helium` is `agent: antigravity`), so only
    // resolving unqualified roles against the workflow's own pack flags `.claude/settings.json`.
    let pack = "  mixed:
    phases:
      make:
        role: agy-builder
        prompt: make
        then: { script: done.js, tokens: [done, check], on: { done: { end: done }, check: verify } }
      verify: { role: agy-reviewer-helium, prompt: verify }
roles:
  agy-builder: { agent: antigravity, model: helium }
  agy-reviewer-helium: { agent: claude }
";
    let (mut fx, _, _, run) = start_pack_with_setup(
        &report_with(&root, &[]),
        setup,
        "mixed",
        pack,
        &[(
            "done.js",
            answers_with("{ status: 'ok', outputs: { token: 'done' } }"),
        )],
        |_| {},
    );

    let state = wait_final(&mut fx, &run);
    if !matches!(state, RunState::Ended { .. }) {
        let review = wait_item(&mut fx, &run, QueueKind::Review);
        panic!("expected Ended, got {state:?}: {}", review.title);
    }
    wait_ended(&mut fx, &run);
    assert_eq!(
        run_get(&mut fx, &run).summary.config_edits,
        vec![".claude/settings.json".to_string()]
    );

    let ack = wait_item(&mut fx, &run, QueueKind::Acknowledge);
    let review = wait_item(&mut fx, &run, QueueKind::Review);
    match answer(&mut fx, &review, QueueAnswer::Accept {}) {
        QueueAnswerResult::Refused { message } => {
            assert!(message.contains(".claude/settings.json"), "{message}");
        }
        other => panic!("expected refused integrate before ack, got {other:?}"),
    }
    assert_eq!(
        answer(&mut fx, &ack, QueueAnswer::Acknowledge {}),
        QueueAnswerResult::Done {}
    );
    match answer(&mut fx, &review, QueueAnswer::Accept {}) {
        QueueAnswerResult::Merged { .. } => {}
        other => panic!("expected merged integrate after ack, got {other:?}"),
    }
}
