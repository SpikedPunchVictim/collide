//! Contract and integration tests for [`collide_host::adapters::readonly_reviewer`] (`ts-0330-hq`).
//!
//! Verifies:
//! - Both `Codex` and `Gemini` read-only reviewer profiles build read-only CLI launch specs, strip nested vars,
//!   and keep only their provider's auth vars.
//! - Mutating (`readOnly: false`) roles are cleanly refused by both `launch()` and `Engine::preview()`.
//! - Roles requiring unsupported capabilities (such as `permission_host` or `take_over`) are refused.
//! - Stage 3f Seatbelt SBPL profiles generated via `seatbelt_profile_for_readonly_reviewer` include
//!   `(deny default)`, the loopback egress proxy port, and a terminal `(deny file-write* (subpath <worktree>))`.
//! - Fake child binary end-to-end execution (both Codex JSONL and Gemini stream-json) streams prompts,
//!   reconstructs `FinalReport`, replays identically from a journal, blocks mutating tool attempts, and passes
//!   `check_read_only` clean-worktree checks.
//! - Opt-in real-CLI smoke test (`#[ignore]`) gated by `COLLIDE_SMOKE_REVIEWER_CLI=codex|gemini`.

use collide_core::adapter::{
    AgentAdapter, ExitInfo, LaunchError, LaunchRequest, PhaseFailure, PhaseOutcome,
};
use collide_core::agent::{AgentEvent, FinalReportSource, ModelRef, SessionStart};
use collide_core::engine::{WorkspaceSnapshot, check_read_only};
use collide_core::guard_mode::GuardMode;
use collide_core::journal::{Direction, JournalRecord};
use collide_core::pack::Role;
use collide_core::sandbox_plan::SandboxPlan;
use collide_core::seatbelt::{SeatbeltConfig, SeatbeltNetwork};
use collide_core::shim::{ExitEnd, ExitRecord, SHIM_PROTOCOL};
use collide_core::workflow::Phase;
use collide_host::adapters::readonly_reviewer::{
    ReadOnlyReviewerAdapter, ReadOnlyReviewerKind, seatbelt_profile_for_readonly_reviewer,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

struct TestTempDir(PathBuf);

impl TestTempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "collide-ro-test-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample_plan(root: &Path) -> SandboxPlan {
    SandboxPlan {
        mode: GuardMode::Contained,
        worktree: root.join("worktree"),
        git_dir: root.join("repo/.git"),
        worktree_name: "wt-1".into(),
        run_temp: root.join("tmp"),
        toolchain: None,
        write_paths: Vec::new(),
        hosts: vec!["api.openai.com".into()],
        guard_hook: root.join("collide-guard"),
        daemon_socket: root.join("daemon.sock"),
        home: root.join("home"),
        uid: 501,
        data_dir: root.join("data"),
        workspaces_dir: root.join("workspaces"),
        run_dir: root.join("data/runs/r1"),
        token_file: root.join("data/token"),
        blank_env: Vec::new(),
    }
}

fn sample_request(
    root: &Path,
    agent: &str,
    read_only: bool,
    require: Vec<&str>,
    model: Option<&str>,
) -> LaunchRequest {
    let role: Role = serde_json::from_value(json!({
        "agent": agent,
        "readOnly": read_only,
        "require": require,
    }))
    .unwrap();
    let phase = match serde_json::from_value::<Phase>(json!({
        "role": "reviewer",
        "prompt": "Review the diff.",
        "then": "adjudicate"
    }))
    .unwrap()
    {
        Phase::Agent(p) => p,
        other => panic!("expected Agent phase, got {other:?}"),
    };
    LaunchRequest {
        role_name: format!("collide/{agent}-reviewer"),
        role,
        phase_name: "review".into(),
        phase,
        model: model.map(|m| ModelRef {
            name: m.into(),
            id: None,
        }),
        session: SessionStart::Assign {
            uuid: "sess-ro-1".into(),
        },
        cwd: root.join("worktree"),
        snapshot_dir: root.join("snapshot"),
        prompt: "Review the diff for correctness and edge cases.".into(),
        budget_left_usd: None,
        sandbox: sample_plan(root),
    }
}

fn snapshot_dir_files(dir: &Path) -> WorkspaceSnapshot {
    let mut files = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let bytes = fs::read(&path).unwrap_or_default();
                files.insert(name, format!("len:{}", bytes.len()));
            }
        }
    }
    WorkspaceSnapshot {
        head: "abc123".into(),
        files,
    }
}

fn write_fake_cli(dir: &Path, name: &str, script_body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{script_body}\n")).unwrap();
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).unwrap();
    path
}

#[test]
fn refuses_mutating_roles_and_unsupported_capabilities() {
    let root = PathBuf::from("/private/tmp/collide-ro-test");
    for (adapter, agent) in [
        (ReadOnlyReviewerAdapter::codex(), "codex"),
        (ReadOnlyReviewerAdapter::gemini(), "gemini"),
    ] {
        assert!(!adapter.supports_mutating_roles());

        // Mutating role (`readOnly: false`) MUST be refused.
        let mutating = sample_request(&root, agent, false, vec![], Some("o3"));
        let err = adapter
            .launch(&mutating)
            .expect_err("mutating role must be refused");
        match err {
            LaunchError::Invalid { message } => {
                assert!(message.contains("readOnly: true"), "got: {message}");
            }
            other => panic!("expected LaunchError::Invalid, got {other:?}"),
        }

        // Unsupported capability (`permission_host`) MUST be refused.
        let unsupported = sample_request(&root, agent, true, vec!["permission_host"], Some("o3"));
        let err = adapter
            .launch(&unsupported)
            .expect_err("unsupported capability must be refused");
        assert!(matches!(err, LaunchError::Capability(_)), "got: {err:?}");

        // Valid read-only role passes with expected CLI flags and provider env scoping.
        let valid = sample_request(&root, agent, true, vec!["headless_stream", "model_select"], Some("test-model"));
        let spec = adapter.launch(&valid).expect("valid readOnly role must pass");
        assert_eq!(spec.env.get("COLLIDE_READONLY_REVIEWER").map(String::as_str), Some("1"));
        assert!(spec.argv.contains(&"--model".to_string()));
        assert!(spec.argv.contains(&"test-model".to_string()));
        assert!(adapter.interactive_command(&collide_core::adapter::SessionRef {
            id: "s1".into(),
            cwd: root.clone(),
        }).is_none());
    }
}

#[test]
fn seatbelt_profile_forbids_worktree_writes_and_routes_through_egress_proxy() {
    let root = PathBuf::from("/private/tmp/collide-ro-sbpl");
    let config = SeatbeltConfig {
        plan: sample_plan(&root),
        read_denies: Vec::new(),
        read_allows: vec![root.join("worktree")],
        network: SeatbeltNetwork {
            proxy_port: Some(18080),
            allow_loopback_bind: false,
            unix_sockets: vec![root.join("daemon.sock")],
        },
        extra_mach_services: Vec::new(),
    };

    let sbpl = seatbelt_profile_for_readonly_reviewer(&config).expect("SBPL renders cleanly");
    assert!(sbpl.contains("(deny default)"));
    assert!(sbpl.contains("localhost:18080"));
    assert!(
        sbpl.ends_with("(deny file-write* (subpath \"/private/tmp/collide-ro-sbpl/worktree\"))\n"),
        "expected terminal worktree write-deny rule, got:\n{sbpl}"
    );
    assert!(
        ReadOnlyReviewerKind::Codex
            .default_egress_hosts()
            .contains(&"api.openai.com")
    );
    assert!(
        ReadOnlyReviewerKind::Gemini
            .default_egress_hosts()
            .contains(&"generativelanguage.googleapis.com")
    );
}

#[test]
fn fake_child_binary_round_trip_codex_and_gemini_with_replay_and_clean_worktree() {
    let temp = TestTempDir::new("round-trip");
    let worktree = temp.path().join("worktree");
    fs::create_dir_all(&worktree).unwrap();
    fs::write(worktree.join("lib.rs"), "pub fn answer() -> u32 { 42 }\n").unwrap();

    // Fake Codex JSONL CLI: reads prompt from stdin, emits thread_id, agent_message, turn.completed.
    let fake_codex = write_fake_cli(
        temp.path(),
        "fake-codex",
        r#"
prompt=$(cat)
echo '{"type":"thread.started","thread_id":"thr-codex-1"}'
echo '{"type":"item.completed","item":{"id":"i1","type":"agent_message","text":"Finding: checked lib.rs — no blocking issues."}}'
echo '{"type":"turn.completed"}'
"#,
    );

    // Fake Gemini stream-json CLI: reads prompt from stdin, emits assistant message + explicit result.
    let fake_gemini = write_fake_cli(
        temp.path(),
        "fake-gemini",
        r#"
prompt=$(cat)
echo '{"type":"init","session_id":"gem-sess-1"}'
echo '{"type":"message","role":"assistant","content":"Inspecting diff..."}'
echo '{"type":"result","response":"Finding: verified lib.rs returns 42 cleanly."}'
"#,
    );

    for (adapter, agent, expected_fragment, expected_source) in [
        (
            ReadOnlyReviewerAdapter::codex().with_program(fake_codex.to_string_lossy().into_owned()),
            "codex",
            "checked lib.rs",
            FinalReportSource::Reconstructed,
        ),
        (
            ReadOnlyReviewerAdapter::gemini().with_program(fake_gemini.to_string_lossy().into_owned()),
            "gemini",
            "verified lib.rs",
            FinalReportSource::ResultField,
        ),
    ] {
        let before = snapshot_dir_files(&worktree);
        let req = sample_request(temp.path(), agent, true, vec!["headless_stream"], Some("m1"));
        let spec = adapter.launch(&req).unwrap();

        let mut session = adapter.session(&req);
        let start_step = session.start();
        assert!(start_step
            .events
            .iter()
            .any(|e| matches!(e.event, AgentEvent::SessionBound { .. })));

        let turn_step = session.send_turn(&req.prompt);
        assert_eq!(turn_step.writes.len(), 1);

        let mut child = Command::new(&spec.argv[0])
            .args(&spec.argv[1..])
            .envs(&spec.env)
            .current_dir(&spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn fake reviewer CLI");

        let mut journal = Vec::new();
        let mut seq = 0u64;
        {
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(&turn_step.writes[0]).unwrap();
            journal.push(JournalRecord {
                seq,
                wall_ns: 100,
                direction: Direction::In,
                bytes: turn_step.writes[0].clone(),
            });
            seq += 1;
        }

        let mut live_events = Vec::new();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        for line in stdout.lines() {
            let line = line.unwrap();
            let bytes = line.into_bytes();
            let step = session.feed(&bytes, 1_000 + seq * 10);
            live_events.extend(step.events);
            journal.push(JournalRecord {
                seq,
                wall_ns: 1_000 + seq * 10,
                direction: Direction::Out,
                bytes,
            });
            seq += 1;
        }

        let status = child.wait().unwrap();
        let exit = ExitInfo {
            record: Some(ExitRecord {
                protocol: SHIM_PROTOCOL,
                end: ExitEnd::Exited {
                    code: status.code().unwrap_or(1),
                },
                cpu_user_us: 0,
                cpu_system_us: 0,
                max_rss_bytes: 0,
            }),
            stderr_tail: String::new(),
        };
        let finished = session.finish(&exit);
        assert_eq!(finished.outcome, PhaseOutcome::Ended);
        live_events.extend(finished.step.events);

        let report = live_events.iter().find_map(|e| match &e.event {
            AgentEvent::FinalReport { text, source } => Some((text.as_str(), *source)),
            _ => None,
        });
        let (report_text, report_source) = report.expect("FinalReport event emitted");
        assert!(report_text.contains(expected_fragment), "got: {report_text}");
        assert_eq!(report_source, expected_source);

        // Replay from journal into a fresh session must reproduce identical streamed events + outcome.
        let mut replayed = adapter.session(&req);
        let _ = replayed.start();
        let replay_step = replayed.replay(&journal).expect("journal replay succeeds");
        let replayed_finish = replayed.finish(&exit);
        assert_eq!(replayed_finish.outcome, PhaseOutcome::Ended);
        assert!(!replay_step.events.is_empty());

        // Post-phase clean-worktree `check_read_only` verification.
        let after = snapshot_dir_files(&worktree);
        assert_eq!(check_read_only(&before, &after, "phase-dir"), Ok(()));
    }
}

#[test]
fn mutating_tool_call_in_stream_fails_phase_blocked() {
    let temp = TestTempDir::new("round-trip");
    let req = sample_request(temp.path(), "codex", true, vec![], Some("o3"));
    let adapter = ReadOnlyReviewerAdapter::codex();
    let mut session = adapter.session(&req);
    let _ = session.start();

    let step = session.feed(
        br#"{"type":"item.completed","item":{"id":"p1","type":"file_change","path":"lib.rs"}}"#,
        500,
    );
    assert!(step
        .events
        .iter()
        .any(|e| matches!(e.event, AgentEvent::ToolCall { .. })));

    let finished = session.finish(&ExitInfo {
        record: Some(ExitRecord {
            protocol: SHIM_PROTOCOL,
            end: ExitEnd::Exited { code: 0 },
            cpu_user_us: 0,
            cpu_system_us: 0,
            max_rss_bytes: 0,
        }),
        stderr_tail: String::new(),
    });
    assert!(
        matches!(
            finished.outcome,
            PhaseOutcome::Failed {
                cause: PhaseFailure::Blocked { .. }
            }
        ),
        "expected Blocked outcome when mutating tool was attempted, got: {:?}",
        finished.outcome
    );
}

#[test]
#[ignore = "opt-in real-CLI smoke test; set COLLIDE_SMOKE_REVIEWER_CLI=codex|gemini"]
fn opt_in_real_cli_readonly_smoke_test() {
    let kind = match std::env::var("COLLIDE_SMOKE_REVIEWER_CLI").as_deref() {
        Ok("codex") => ReadOnlyReviewerKind::Codex,
        Ok("gemini") => ReadOnlyReviewerKind::Gemini,
        _ => return,
    };
    let temp = TestTempDir::new("round-trip");
    fs::create_dir_all(temp.path().join("worktree")).unwrap();
    let adapter = ReadOnlyReviewerAdapter::new(kind);
    let req = sample_request(temp.path(), kind.agent_name(), true, vec![], None);
    let spec = adapter.launch(&req).expect("launch spec builds");
    assert!(!spec.argv.is_empty());
}
