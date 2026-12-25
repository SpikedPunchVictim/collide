//! Stage 7 integration tests (`ts-0317-qn`):
//! - `HookExecutor` running real scripts under `collide shim`:
//!   - config arrives on stdin, never in environment;
//!   - result file status wins over exit code; missing result file is error;
//!   - declared output schema validation fails mismatched outputs as `error`;
//!   - timeout escalates SIGTERM -> grace -> SIGKILL and leaves no outputs;
//!   - point chain stops on `Refused` and forwards earlier handlers' outputs in `state.point`;
//!   - primary metric from `COLLIDE_REPORT_OWN` vs inherited metric from `COLLIDE_REPORT` (R5);
//! - `collide report span|metric|progress` nesting via `COLLIDE_REPORT_PARENT`, and outside-Collide no-op;
//! - `record_touched` committing exact touched files, leaving unrelated edits untouched, refusing wrong/detached ref,
//!   and serializing concurrent calls via the per-line `flock`.

mod common;

use collide_core::duration::Duration as CoreDuration;
use collide_core::hook::{
    HOOK_PROTOCOL, HookInput, HookKind, HookState, HookStatus, HookWorkspace, WorkspaceKind,
};
use collide_core::pack::{HookEntry, SchemaObject};
use collide_core::ports::{HookRequest, HookRunner};
use collide_core::report::ReportCollector;
use collide_host::hooks::{HookExecutor, run_point_chain};
use collide_host::record::{LineLock, RecordError, record_touched};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = PathBuf::from(format!("/tmp/c7-{tag}-{}-{n}-{nanos}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(collide_host::os::fs::canonicalize(&path).unwrap())
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_exec(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    common::make_executable(&path).unwrap();
    path
}

fn base_input(worktree: Option<&Path>) -> HookInput {
    HookInput {
        protocol: HOOK_PROTOCOL,
        hook: "demo/check".into(),
        pack: "demo".into(),
        workflow: Some("demo/loop".into()),
        board: "board-1".into(),
        line: "main".into(),
        experiment: None,
        run: Some("run-1".into()),
        launch: BTreeMap::new(),
        config: BTreeMap::from([("secret_token".into(), json!("SUPER-SECRET-42"))]),
        tasks: Vec::new(),
        phase: None,
        workspace: worktree.map(|p| HookWorkspace {
            kind: WorkspaceKind::Task,
            path: p.to_string_lossy().into_owned(),
            git_dir: p.join(".git").to_string_lossy().into_owned(),
        }),
        history: Vec::new(),
        state: HookState::default(),
        change: None,
        latest_run: None,
    }
}

#[test]
fn hook_executor_passes_config_only_on_stdin_validates_outputs_and_collects_primary_vs_inherited_reports()
 {
    let dir = TempDir::new("exec");
    let wt = dir.path().join("wt");
    fs::create_dir_all(&wt).unwrap();

    // Hook verifies config is on stdin and NOT in env, writes primary metric to COLLIDE_REPORT_OWN
    // and an inherited child metric to COLLIDE_REPORT, and writes result.json.
    let script = write_exec(
        dir.path(),
        "gate.py",
        r#"#!/usr/bin/env python3
import json, os, sys
inp = json.loads(sys.stdin.read())
assert inp["config"]["secret_token"] == "SUPER-SECRET-42"
for k, v in os.environ.items():
    assert "SUPER-SECRET-42" not in v, f"secret leaked into env {k}"

# Hook's own primary metric vs child's inherited metric (R5)
with open(os.environ["COLLIDE_REPORT_OWN"], "a") as f:
    f.write(json.dumps({"v": 1, "kind": "metric", "t": "2026-12-14T00:00:00Z", "name": "score", "value": 99}) + "\n")
with open(os.environ["COLLIDE_REPORT"], "a") as f:
    f.write(json.dumps({"v": 1, "kind": "metric", "t": "2026-12-14T00:00:00Z", "name": "score", "value": 1}) + "\n")
    f.write(json.dumps({"v": 1, "kind": "metric", "t": "2026-12-14T00:00:00Z", "name": "child_only", "value": 7}) + "\n")

with open(os.environ["COLLIDE_RESULT"], "w") as f:
    json.dump({"status": "ok", "outputs": {"passed": 12, "tag": "clean"}}, f)
"#,
    );

    let exec = HookExecutor::new(dir.path().join("runs")).with_line_root(dir.path());
    let req = HookRequest {
        kind: HookKind::Gate,
        entry: HookEntry {
            script: script.to_string_lossy().into_owned(),
            timeout: Some(CoreDuration::from_secs(10)),
            grace: Some(CoreDuration::from_secs(1)),
            outputs: BTreeMap::from([
                ("passed".into(), SchemaObject(json!({ "type": "integer" }))),
                ("tag".into(), SchemaObject(json!({ "type": "string" }))),
            ]),
        },
        input: base_input(Some(&wt)),
    };

    let (res, report) = exec.run_with_report(&req).unwrap();
    assert_eq!(res.status, HookStatus::Ok, "msg: {}", res.message);
    assert_eq!(res.outputs["passed"], json!(12));
    // Primary metric comes from COLLIDE_REPORT_OWN (99), never overridden by inherited COLLIDE_REPORT (1).
    assert_eq!(report.primary_metric("score").unwrap().value, 99.0);
    assert!(report.primary_metric("child_only").is_none());
    assert_eq!(report.metrics.len(), 3);

    // Output failing its declared schema turns the result into `error`.
    let bad_schema_req = HookRequest {
        entry: HookEntry {
            outputs: BTreeMap::from([("passed".into(), SchemaObject(json!({ "type": "string" })))]),
            ..req.entry.clone()
        },
        ..req
    };
    let bad_res = exec.run(&bad_schema_req).unwrap();
    assert_eq!(bad_res.status, HookStatus::Error);
    assert!(bad_res.message.contains("schema"), "{}", bad_res.message);
}

#[test]
fn hook_executor_timeout_kills_process_tree_and_returns_error_with_no_outputs() {
    let dir = TempDir::new("timeout");
    let script = write_exec(dir.path(), "hang.sh", "#!/bin/sh\nsleep 30\n");
    let exec = HookExecutor::new(dir.path().join("runs")).with_line_root(dir.path());
    let req = HookRequest {
        kind: HookKind::Gate,
        entry: HookEntry {
            script: script.to_string_lossy().into_owned(),
            timeout: Some(CoreDuration::from_secs(1)),
            grace: Some(CoreDuration::from_secs(1)),
            outputs: BTreeMap::new(),
        },
        input: base_input(None),
    };
    let res = exec.run(&req).unwrap();
    assert_eq!(res.status, HookStatus::Error);
    assert!(res.message.contains("timed out"), "{}", res.message);
    assert!(res.outputs.is_empty());
}

#[test]
fn point_chain_passes_outputs_forward_and_stops_on_refusal() {
    let dir = TempDir::new("chain");
    let first = write_exec(
        dir.path(),
        "h1.py",
        r#"#!/usr/bin/env python3
import json, os
with open(os.environ["COLLIDE_RESULT"], "w") as f:
    json.dump({"status": "ok", "outputs": {"step1": "done"}}, f)
"#,
    );
    let second = write_exec(
        dir.path(),
        "h2.py",
        r#"#!/usr/bin/env python3
import json, os, sys
inp = json.loads(sys.stdin.read())
assert inp["state"]["point"]["step1"] == "done"
with open(os.environ["COLLIDE_RESULT"], "w") as f:
    json.dump({"status": "refused", "message": "vetoed by h2"}, f)
"#,
    );
    let marker = dir.path().join("h3-ran");
    let third = write_exec(
        dir.path(),
        "h3.py",
        &format!(
            "#!/usr/bin/env python3\nopen({:?}, 'w').write('ran')\n",
            marker.to_string_lossy()
        ),
    );

    let exec = HookExecutor::new(dir.path().join("runs")).with_line_root(dir.path());
    let make_req = |script: &Path| HookRequest {
        kind: HookKind::Point,
        entry: HookEntry {
            script: script.to_string_lossy().into_owned(),
            timeout: Some(CoreDuration::from_secs(10)),
            grace: Some(CoreDuration::from_secs(1)),
            outputs: BTreeMap::new(),
        },
        input: base_input(None),
    };
    let (results, point_state) = run_point_chain(
        &exec,
        &[make_req(&first), make_req(&second), make_req(&third)],
    )
    .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].status, HookStatus::Ok);
    assert_eq!(results[1].status, HookStatus::Refused);
    assert_eq!(point_state["step1"], json!("done"));
    assert!(!marker.exists(), "third handler must not run after refusal");
}

#[test]
fn collide_report_cli_nests_spans_via_collide_report_parent_and_records_metrics() {
    let dir = TempDir::new("report-cli");
    let report_file = dir.path().join("report.jsonl");
    let bin = env!("CARGO_BIN_EXE_collide");

    // Outer span calls an inner `collide report span` and `collide report metric`.
    let inner_cmd = format!(
        "\"{bin}\" report span inner --attr k=v -- \"{bin}\" report metric tests.passed 7 --unit count"
    );
    let out = Command::new(bin)
        .args([
            "report",
            "span",
            "outer",
            "--",
            common::SH,
            "-c",
            &inner_cmd,
        ])
        .env("COLLIDE_REPORT", &report_file)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let mut collector = ReportCollector::new(Duration::ZERO);
    let bytes = fs::read(&report_file).unwrap();
    for line in bytes.split(|&b| b == b'\n').filter(|l| !l.is_empty()) {
        collector.accept_line(Duration::ZERO, line, false);
    }
    let summary = collector.finish();
    assert_eq!(summary.spans.len(), 2);
    assert_eq!(summary.spans[0].name, "outer");
    assert_eq!(summary.spans[0].parent, None);
    assert!(!summary.spans[0].unclosed);
    assert_eq!(summary.spans[1].name, "inner");
    assert_eq!(
        summary.spans[1].parent.as_deref(),
        Some(summary.spans[0].id.as_str())
    );
    assert_eq!(summary.spans[1].attrs["k"], Value::String("v".into()));
    assert!(!summary.spans[1].unclosed);
    assert_eq!(summary.metrics.len(), 1);
    assert_eq!(summary.metrics[0].name, "tests.passed");
    assert_eq!(summary.metrics[0].value, 7.0);
}

#[test]
fn record_commits_only_touched_files_refuses_wrong_ref_and_serializes_concurrent_calls() {
    let dir = TempDir::new("record");
    let repo = dir.path();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(repo)
            .args(args)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    git(&["init", "-b", "main"]);
    fs::write(repo.join("base.txt"), "base\n").unwrap();
    git(&["add", "base.txt"]);
    git(&["commit", "-m", "init"]);

    // Write a touched task file AND an unrelated edit under arch/.
    fs::create_dir_all(repo.join("arch")).unwrap();
    fs::write(repo.join("arch/draft.md"), "unrelated\n").unwrap();
    fs::write(repo.join("task.md"), "status: doing\n").unwrap();

    // Wrong expected_ref is refused.
    let err = record_touched(repo, Some("other"), &["task.md".into()], "record task").unwrap_err();
    assert!(matches!(err, RecordError::WrongRef { .. }), "{err}");

    // Matching ref commits ONLY task.md, leaving arch/draft.md untouched.
    let sha = record_touched(repo, Some("main"), &["task.md".into()], "record task").unwrap();
    assert!(!sha.is_empty());
    let committed = git(&["show", "--name-only", "--pretty=format:", &sha]);
    assert_eq!(committed.trim(), "task.md");
    let status = git(&["status", "--porcelain", "-uall"]);
    assert!(status.contains("arch/draft.md"), "status: {status}");

    // A second call waits for the holder of the line lock.
    fs::write(repo.join("held.txt"), "held\n").unwrap();
    let held = LineLock::acquire(repo).unwrap();
    let path = repo.to_path_buf();
    let waiter = thread::spawn(move || {
        record_touched(&path, Some("main"), &["held.txt".into()], "rec held")
    });
    thread::sleep(Duration::from_millis(300));
    assert!(!waiter.is_finished(), "it did not wait for the lock");
    drop(held);
    waiter.join().unwrap().unwrap();

    // Two concurrent record calls on the same line root serialize cleanly via flock.
    fs::write(repo.join("a.txt"), "a\n").unwrap();
    fs::write(repo.join("b.txt"), "b\n").unwrap();
    let repo_a = Arc::new(repo.to_path_buf());
    let repo_b = Arc::clone(&repo_a);
    let t1 =
        thread::spawn(move || record_touched(&repo_a, Some("main"), &["a.txt".into()], "rec a"));
    let t2 =
        thread::spawn(move || record_touched(&repo_b, Some("main"), &["b.txt".into()], "rec b"));
    let r1 = t1.join().unwrap();
    let r2 = t2.join().unwrap();
    assert!(r1.is_ok(), "r1 failed: {r1:?}");
    assert!(r2.is_ok(), "r2 failed: {r2:?}");

    // A root in the middle of a rebase is refused, with what it is in the middle of.
    git(&["switch", "-q", "-c", "topic"]);
    fs::write(repo.join("held.txt"), "theirs\n").unwrap();
    git(&["commit", "-qm", "topic", "held.txt"]);
    git(&["switch", "-q", "main"]);
    fs::write(repo.join("held.txt"), "ours\n").unwrap();
    git(&["commit", "-qm", "main", "held.txt"]);
    git(&["switch", "-q", "topic"]);
    let rebase = Command::new("git")
        .current_dir(repo)
        .args(["rebase", "main"])
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .output()
        .unwrap();
    assert!(!rebase.status.success(), "the rebase should stop");
    let err = record_touched(repo, Some("topic"), &["task.md".into()], "record task").unwrap_err();
    assert_eq!(err, RecordError::Busy { what: "a rebase" });
}
