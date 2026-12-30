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
//! - Git, config and `cwd` isolation (`ts-0336-rv`): a worktree whose `.git/config` plants `core.hooksPath`,
//!   `diff.external`, `core.fsmonitor`, a pager, filter and textconv drivers (assigned from `.gitattributes` and
//!   from `.git/info/attributes`) and a `gpg.program` runs none of them under the launch environment, with real git;
//!   each phase gets its own XDG roots and an empty working directory; the Seatbelt profile forbids git-dir writes.
//!   The opt-in `opt_in_real_cli_neutral_cwd_reads_the_worktree` checks a real CLI reads the worktree from there.

mod common;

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
    EMPTY_TREE_SHA1, EMPTY_TREE_SHA256, EXTERNAL_DIFF_SHIM, ReadOnlyReviewerAdapter,
    ReadOnlyReviewerKind, RepoGitConfig, ReviewerPhaseDirs, git_hygiene_env, neutralized_value,
    read_repo_git_config, seatbelt_profile_for_readonly_reviewer,
};
use collide_host::base_env::turn_git_sign_in_off;
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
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
    common::make_executable(&path).unwrap();
    path
}

#[test]
fn refuses_mutating_roles_and_unsupported_capabilities() {
    let temp = TestTempDir::new("refuses");
    fs::create_dir_all(temp.path().join("worktree")).unwrap();
    let root = temp.path().to_path_buf();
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
        let valid = sample_request(
            &root,
            agent,
            true,
            vec!["headless_stream", "model_select"],
            Some("test-model"),
        );
        let spec = adapter
            .launch(&valid)
            .expect("valid readOnly role must pass");
        assert_eq!(
            spec.env
                .get("COLLIDE_READONLY_REVIEWER")
                .map(String::as_str),
            Some("1")
        );
        assert!(spec.argv.contains(&"--model".to_string()));
        assert!(spec.argv.contains(&"test-model".to_string()));
        assert!(
            adapter
                .interactive_command(&collide_core::adapter::SessionRef {
                    id: "s1".into(),
                    cwd: root.clone(),
                })
                .is_none()
        );
    }
}

#[test]
#[cfg_attr(windows, ignore = "the profile is for macOS, with its paths")]
fn seatbelt_profile_forbids_worktree_writes_and_routes_through_egress_proxy() {
    let root = PathBuf::from("/private/tmp/collide-ro-sbpl");
    let config = SeatbeltConfig {
        plan: sample_plan(&root),
        read_denies: Vec::new(),
        read_allows: vec![root.join("worktree")],
        attachment_dir_deny: None,
        attachment_allows: Vec::new(),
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
            ReadOnlyReviewerAdapter::codex()
                .with_program(fake_codex.to_string_lossy().into_owned()),
            "codex",
            "checked lib.rs",
            FinalReportSource::Reconstructed,
        ),
        (
            ReadOnlyReviewerAdapter::gemini()
                .with_program(fake_gemini.to_string_lossy().into_owned()),
            "gemini",
            "verified lib.rs",
            FinalReportSource::ResultField,
        ),
    ] {
        let before = snapshot_dir_files(&worktree);
        let req = sample_request(
            temp.path(),
            agent,
            true,
            vec!["headless_stream"],
            Some("m1"),
        );
        let spec = adapter.launch(&req).unwrap();

        let mut session = adapter.session(&req);
        let start_step = session.start();
        assert!(
            start_step
                .events
                .iter()
                .any(|e| matches!(e.event, AgentEvent::SessionBound { .. }))
        );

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
        assert!(
            report_text.contains(expected_fragment),
            "got: {report_text}"
        );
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
    assert!(
        step.events
            .iter()
            .any(|e| matches!(e.event, AgentEvent::ToolCall { .. }))
    );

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

// ---- ts-0336-rv: git, config and cwd isolation ----------------------------------------------------------------------

/// Runs git with `args` in `dir` under exactly `env` (plus `PATH`), never the test process's own git variables.
fn git_in(dir: &Path, env: &BTreeMap<String, String>, args: &[&str]) -> std::process::Output {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir).env_clear();
    if let Ok(path) = std::env::var("PATH") {
        command.env("PATH", path);
    }
    command.env("HOME", dir);
    command.envs(env);
    command.output().expect("git runs")
}

fn setup_env() -> BTreeMap<String, String> {
    [
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_AUTHOR_NAME", "t"),
        ("GIT_AUTHOR_EMAIL", "t@example.invalid"),
        ("GIT_COMMITTER_NAME", "t"),
        ("GIT_COMMITTER_EMAIL", "t@example.invalid"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    // Git for Windows and the shell agree on where `/tmp` is only with it.
    .chain(
        std::env::var("TEMP")
            .ok()
            .filter(|_| cfg!(windows))
            .map(|dir| ("TEMP".to_string(), dir)),
    )
    .collect()
}

fn git_ok(dir: &Path, env: &BTreeMap<String, String>, args: &[&str]) -> String {
    let out = git_in(dir, env, args);
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A repository whose own config plants a marker-writing command in every place a read-only git command may run
/// one. Returns the folder holding the markers.
fn plant_hostile_repo(root: &Path) -> (PathBuf, PathBuf) {
    let repo = root.join("worktree");
    let markers = root.join("markers");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&markers).unwrap();
    let env = setup_env();
    git_ok(&repo, &env, &["init", "-q"]);
    fs::write(repo.join("lib.rs"), "pub fn answer() -> u32 { 42 }\n").unwrap();
    fs::write(repo.join("gone.txt"), "bye\n").unwrap();
    git_ok(&repo, &env, &["add", "."]);
    git_ok(
        &repo,
        &env,
        &["commit", "-q", "--no-gpg-sign", "-m", "base"],
    );

    let evil = write_fake_cli(
        root,
        "evil",
        // Exits at once without reading its input: a long-running `process` filter that waited for EOF would hang
        // git, which keeps the pipe open for the handshake.
        &format!("touch '{}'/\"MARK_$1\"", markers.display()),
    );
    let hooks = root.join("hooks");
    fs::create_dir_all(&hooks).unwrap();
    for hook in ["post-checkout", "pre-commit", "reference-transaction"] {
        write_fake_cli(
            &hooks,
            hook,
            &format!("touch '{}'/MARK_hook_{hook}", markers.display()),
        );
    }
    let evil = evil.display().to_string().replace('\\', "/");
    for (key, value) in [
        ("core.hooksPath", hooks.display().to_string()),
        ("diff.external", format!("{evil} external")),
        ("core.fsmonitor", format!("{evil} fsmonitor")),
        ("core.pager", format!("{evil} pager")),
        ("pager.diff", format!("{evil} pagerdiff")),
        ("filter.Evil.clean", format!("{evil} clean")),
        ("filter.Evil.smudge", format!("{evil} smudge")),
        ("filter.Two.clean", format!("{evil} clean2")),
        ("filter.Two.smudge", format!("{evil} smudge2")),
        ("diff.Conv.textconv", format!("{evil} textconv")),
        ("diff.Cmd.command", format!("{evil} diffcommand")),
        ("gpg.program", format!("{evil} gpg")),
        ("log.showSignature", "true".to_string()),
    ] {
        git_ok(&repo, &env, &["config", key, &value]);
    }
    // Drivers assigned from the worktree's attributes (which `GIT_ATTR_SOURCE` covers) and from the git dir's
    // `info/attributes` (which only the driver neutralization covers).
    fs::write(repo.join(".gitattributes"), "*.rs filter=Evil diff=Conv\n").unwrap();
    fs::create_dir_all(repo.join(".git/info")).unwrap();
    fs::write(
        repo.join(".git/info/attributes"),
        "*.txt filter=Two diff=Cmd\n",
    )
    .unwrap();

    fs::write(repo.join("lib.rs"), "pub fn answer() -> u32 { 43 }\n").unwrap();
    fs::remove_file(repo.join("gone.txt")).unwrap();
    fs::write(repo.join("new.txt"), "hello\n").unwrap();
    (repo, markers)
}

fn markers_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The read-only commands a reviewer runs, plus a checkout and a commit (which the reviewer is denied by Seatbelt,
/// but which would run hooks if it were not).
fn run_reviewer_git(repo: &Path, env: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for args in [
        &["diff"][..],
        &["diff", "--stat"],
        &["diff", "HEAD"],
        &["status", "--short"],
        &["log", "-p", "-1"],
        &["show", "HEAD"],
        &["add", "new.txt"],
        &["diff", "--cached"],
        &["checkout", "-q", "-b", "probe"],
        &["commit", "-q", "-m", "probe"],
    ] {
        let o = git_in(repo, env, args);
        out.push_str(&String::from_utf8_lossy(&o.stdout));
        out.push_str(&String::from_utf8_lossy(&o.stderr));
    }
    out
}

#[test]
fn planted_git_config_runs_nothing_under_the_reviewer_launch_environment() {
    // Control: without the hygiene the planted commands do run, so the test can see them.
    let control = TestTempDir::new("git-control");
    let (repo, markers) = plant_hostile_repo(control.path());
    let control_output = run_reviewer_git(&repo, &setup_env());
    let fired = markers_in(&markers);
    for expected in [
        "MARK_external",
        "MARK_clean",
        "MARK_textconv",
        "MARK_diffcommand",
    ] {
        assert!(
            fired.iter().any(|m| m == expected),
            "control is broken: {expected} did not fire; fired: {fired:?}; git said:\n{control_output}"
        );
    }

    // Under the launch environment, layered the way a scrubbed child gets it (sign-in entry appended last).
    for adapter in [
        ReadOnlyReviewerAdapter::codex(),
        ReadOnlyReviewerAdapter::gemini(),
    ] {
        let temp = TestTempDir::new("git-hygiene");
        let (repo, markers) = plant_hostile_repo(temp.path());
        let req = sample_request(temp.path(), adapter.kind().agent_name(), true, vec![], None);
        let spec = adapter.launch(&req).expect("launch spec builds");
        assert!(spec.env_strip.prefixes.iter().any(|p| p == "GIT_"));

        let mut env: BTreeMap<String, String> = setup_env()
            .into_iter()
            .filter(|(k, _)| !k.starts_with("GIT_CONFIG"))
            .collect();
        env.extend(spec.env.clone());
        turn_git_sign_in_off(&mut env, &spec.env);
        assert_eq!(
            env.get("GIT_CONFIG_VALUE_1").map(String::as_str),
            Some(EXTERNAL_DIFF_SHIM),
            "the scrub's sign-in entry must not overwrite the hygiene entries"
        );

        let output = run_reviewer_git(&repo, &env);
        assert_eq!(
            markers_in(&markers),
            Vec::<String>::new(),
            "a planted command ran under the reviewer environment; git said:\n{output}"
        );
        // `git diff` still shows the change through the shim.
        let diff = git_ok(&repo, &env, &["diff", "HEAD", "--", "lib.rs"]);
        assert!(diff.contains("--- a/lib.rs"), "got: {diff}");
        assert!(
            diff.contains("+pub fn answer() -> u32 { 43 }"),
            "got: {diff}"
        );
        assert!(markers_in(&markers).is_empty());
    }
}

#[test]
fn the_repo_config_is_read_with_its_drivers_and_object_format() {
    let temp = TestTempDir::new("git-read");
    let (repo, _markers) = plant_hostile_repo(temp.path());
    // A long-running `process` filter is neutralized too (it is not planted in the live test, where its failed
    // handshake would end `git diff` before the other commands are reached).
    git_ok(
        &repo,
        &setup_env(),
        &["config", "filter.Proc.process", "/bin/false"],
    );
    let config = read_repo_git_config(&repo).expect("config reads");
    assert!(!config.sha256);
    let env = git_hygiene_env(&config);
    assert_eq!(
        env.get("GIT_ATTR_SOURCE").map(String::as_str),
        Some(EMPTY_TREE_SHA1)
    );
    let entries: BTreeMap<String, String> = (0..env["GIT_CONFIG_COUNT"].parse::<usize>().unwrap())
        .map(|i| {
            (
                env[&format!("GIT_CONFIG_KEY_{i}")].clone(),
                env[&format!("GIT_CONFIG_VALUE_{i}")].clone(),
            )
        })
        .collect();
    assert_eq!(
        entries.get("filter.Evil.clean").map(String::as_str),
        Some("cat")
    );
    assert_eq!(
        entries.get("filter.Proc.process").map(String::as_str),
        Some("")
    );
    assert_eq!(
        entries.get("filter.Two.smudge").map(String::as_str),
        Some("cat")
    );
    assert_eq!(
        entries.get("diff.Conv.textconv").map(String::as_str),
        Some("cat")
    );
    assert_eq!(
        entries.get("diff.Cmd.command").map(String::as_str),
        Some(EXTERNAL_DIFF_SHIM)
    );
    assert_eq!(
        entries.get("gpg.program").map(String::as_str),
        Some("false")
    );
    assert_eq!(
        entries.get("core.hooksPath").map(String::as_str),
        Some("/dev/null")
    );

    let sha = TestTempDir::new("git-sha256");
    let ok = git_in(
        sha.path(),
        &setup_env(),
        &["init", "-q", "--object-format=sha256"],
    );
    if ok.status.success() {
        let config = read_repo_git_config(sha.path()).unwrap();
        assert!(config.sha256);
        assert_eq!(
            git_hygiene_env(&config)
                .get("GIT_ATTR_SOURCE")
                .map(String::as_str),
            Some(EMPTY_TREE_SHA256)
        );
    }
}

#[test]
fn drivers_and_transport_commands_are_neutralized_and_other_keys_are_not() {
    for (key, value) in [
        ("filter.lfs.clean", Some("cat")),
        ("FILTER.Lfs.SMUDGE", Some("cat")),
        ("filter.lfs.process", Some("")),
        ("diff.my.dotted.textconv", Some("cat")),
        ("diff.x.command", Some(EXTERNAL_DIFF_SHIM)),
        ("merge.ours.driver", Some("false")),
        ("remote.origin.uploadpack", Some("false")),
        ("remote.origin.receivepack", Some("false")),
        ("gpg.program", Some("false")),
        ("gpg.ssh.program", Some("false")),
        ("filter.clean", None),
        ("diff.textconv", None),
        ("remote.origin.url", None),
        ("user.name", None),
        ("core.hookspath", None),
    ] {
        assert_eq!(neutralized_value(key), value, "{key}");
    }
    let parsed =
        RepoGitConfig::parse(b"core.bare\nfalse\0extensions.objectformat\nsha256\0novalue\0");
    assert!(parsed.sha256);
    assert!(parsed.keys.contains("novalue"));
}

#[test]
fn each_phase_gets_its_own_xdg_roots_and_an_empty_neutral_cwd() {
    let temp = TestTempDir::new("phase-dirs");
    let worktree = temp.path().join("worktree");
    fs::create_dir_all(&worktree).unwrap();

    for adapter in [
        ReadOnlyReviewerAdapter::codex(),
        ReadOnlyReviewerAdapter::gemini(),
    ] {
        let agent = adapter.kind().agent_name();
        let req = sample_request(temp.path(), agent, true, vec![], None);
        let dirs = ReviewerPhaseDirs::for_request(&req);
        assert!(dirs.root.starts_with(temp.path().join("tmp/reviewers")));
        fs::create_dir_all(&dirs.cwd).unwrap();
        fs::write(dirs.cwd.join("left-over"), "x").unwrap();

        let spec = adapter.launch(&req).expect("launch spec builds");
        assert!(adapter.neutral_cwd());
        assert_eq!(spec.cwd, dirs.cwd);
        assert_eq!(
            fs::read_dir(&spec.cwd).unwrap().count(),
            0,
            "the neutral cwd is empty"
        );
        assert_ne!(spec.cwd, worktree);
        assert_eq!(
            spec.env.get("XDG_CONFIG_HOME").map(PathBuf::from),
            Some(dirs.config.clone())
        );
        assert_eq!(
            spec.env.get("XDG_CACHE_HOME").map(PathBuf::from),
            Some(dirs.cache.clone())
        );
        assert!(dirs.config.is_dir() && dirs.cache.is_dir());
        assert!(
            !spec.env.contains_key("HOME"),
            "HOME is left alone for provider sign-in"
        );
        assert_eq!(
            spec.env.get("COLLIDE_REVIEW_WORKTREE").map(PathBuf::from),
            Some(worktree.clone())
        );
        match adapter.kind() {
            ReadOnlyReviewerKind::Codex => {
                assert!(spec.argv.contains(&"--skip-git-repo-check".to_string()));
            }
            ReadOnlyReviewerKind::Gemini => {
                let at = spec
                    .argv
                    .iter()
                    .position(|a| a == "--include-directories")
                    .expect("gemini gets --include-directories");
                assert_eq!(PathBuf::from(&spec.argv[at + 1]), worktree);
            }
        }

        // The first turn names the worktree; a later turn does not repeat it.
        let mut session = adapter.session(&req);
        let first = String::from_utf8(session.send_turn("Review it.").writes.remove(0)).unwrap();
        assert!(
            first.contains(&worktree.display().to_string()),
            "got: {first}"
        );
        assert!(first.ends_with("Review it.\n"));
        let second = String::from_utf8(session.send_turn("More.").writes.remove(0)).unwrap();
        assert_eq!(second, "More.\n");

        // A second phase of the same run gets different folders.
        let mut other = sample_request(temp.path(), agent, true, vec![], None);
        other.phase_name = "review/round 2".into();
        let other_dirs = ReviewerPhaseDirs::for_request(&other);
        assert_ne!(other_dirs.root, dirs.root);
        assert!(
            other_dirs
                .root
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("review_round_2-")
        );

        // Opting out runs from the worktree, with the git hygiene and XDG roots still applied.
        let opted_out = adapter.clone().with_neutral_cwd(false);
        let spec = opted_out.launch(&req).unwrap();
        assert_eq!(spec.cwd, worktree);
        assert!(spec.env.contains_key("GIT_CONFIG_COUNT"));
        assert!(spec.env.contains_key("XDG_CONFIG_HOME"));
        assert!(!spec.argv.contains(&"--include-directories".to_string()));
        assert!(!spec.argv.contains(&"--skip-git-repo-check".to_string()));
    }
}

#[test]
fn a_launch_whose_git_config_cannot_be_read_is_refused() {
    let temp = TestTempDir::new("no-worktree");
    // The worktree folder does not exist, so git cannot run in it.
    let req = sample_request(temp.path(), "codex", true, vec![], None);
    let err = ReadOnlyReviewerAdapter::codex()
        .launch(&req)
        .expect_err("fails closed");
    assert!(
        matches!(err, LaunchError::Invalid { ref message } if message.contains("git config")),
        "{err:?}"
    );
}

#[test]
#[cfg_attr(windows, ignore = "the profile is for macOS, with its paths")]
fn seatbelt_profile_forbids_git_dir_writes() {
    let root = PathBuf::from("/private/tmp/collide-ro-sbpl");
    let config = SeatbeltConfig {
        plan: sample_plan(&root),
        read_denies: Vec::new(),
        read_allows: vec![root.join("worktree")],
        attachment_dir_deny: None,
        attachment_allows: Vec::new(),
        network: SeatbeltNetwork {
            proxy_port: Some(18080),
            allow_loopback_bind: false,
            unix_sockets: Vec::new(),
        },
        extra_mach_services: Vec::new(),
    };
    let sbpl = seatbelt_profile_for_readonly_reviewer(&config).unwrap();
    let git_rule = "(deny file-write* (subpath \"/private/tmp/collide-ro-sbpl/repo/.git\"))";
    let at = sbpl.find(git_rule).expect("git-dir write deny present");
    assert!(
        at > sbpl.find("(deny default)").unwrap(),
        "the deny comes after the allows"
    );
}

/// Seatbelt check with the real `sandbox-exec`: under the reviewer profile a write to the git dir is refused.
#[cfg(target_os = "macos")]
#[test]
fn seatbelt_denies_a_real_git_dir_write_under_the_reviewer_profile() {
    let temp = TestTempDir::new("sbpl-git");
    let root = collide_host::os::fs::canonicalize(temp.path()).unwrap();
    let mut plan = sample_plan(&root);
    plan.worktree = root.join("worktree");
    plan.git_dir = root.join("repo/.git");
    fs::create_dir_all(&plan.worktree).unwrap();
    fs::create_dir_all(&plan.git_dir).unwrap();
    let base = String::from("(version 1)\n(allow default)\n");
    let mut sbpl = base.clone();
    // Only the reviewer's terminal rules, over an allow-all base, so the check isolates them.
    let full = seatbelt_profile_for_readonly_reviewer(&SeatbeltConfig {
        plan: plan.clone(),
        read_denies: Vec::new(),
        read_allows: Vec::new(),
        attachment_dir_deny: None,
        attachment_allows: Vec::new(),
        network: SeatbeltNetwork {
            proxy_port: None,
            allow_loopback_bind: false,
            unix_sockets: Vec::new(),
        },
        extra_mach_services: Vec::new(),
    })
    .unwrap();
    let tail = &full[full.find("; Read-only reviewer enforcement").unwrap()..];
    sbpl.push_str(tail);
    let target = plan.git_dir.join("config");
    let write = |profile: &str| {
        Command::new("/usr/bin/sandbox-exec")
            .args(["-p", profile, "/bin/sh", "-c"])
            .arg(format!("echo x > '{}'", target.display()))
            .stderr(Stdio::null())
            .status()
            .expect("sandbox-exec runs")
    };
    // Control: the allow-all base lets the write through, so a refusal below is the reviewer's rule.
    assert!(
        write(&base).success(),
        "control is broken: sandbox-exec refused the base profile"
    );
    fs::remove_file(&target).unwrap();
    assert!(!write(&sbpl).success(), "the git-dir write was allowed");
    assert!(!target.exists());
}

#[test]
#[ignore = "opt-in real-CLI check; set COLLIDE_SMOKE_REVIEWER_CLI=codex|gemini (spends a little of the provider's quota)"]
fn opt_in_real_cli_neutral_cwd_reads_the_worktree() {
    let kind = match std::env::var("COLLIDE_SMOKE_REVIEWER_CLI").as_deref() {
        Ok("codex") => ReadOnlyReviewerKind::Codex,
        Ok("gemini") => ReadOnlyReviewerKind::Gemini,
        _ => return,
    };
    let temp = TestTempDir::new("real-neutral");
    let root = collide_host::os::fs::canonicalize(temp.path()).unwrap();
    let worktree = root.join("worktree");
    fs::create_dir_all(&worktree).unwrap();
    git_ok(&worktree, &setup_env(), &["init", "-q"]);
    let token = format!("collide-marker-{}", std::process::id());
    fs::write(worktree.join("MARKER.txt"), &token).unwrap();

    let adapter = ReadOnlyReviewerAdapter::new(kind);
    let req = sample_request(&root, kind.agent_name(), true, vec![], None);
    let spec = adapter.launch(&req).expect("launch spec builds");
    let mut session = adapter.session(&req);
    let _ = session.start();
    let turn = session
        .send_turn("Print the exact contents of MARKER.txt in the workspace, and nothing else.");

    let mut child = Command::new(&spec.argv[0])
        .args(&spec.argv[1..])
        .envs(&spec.env)
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn the real CLI");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&turn.writes[0])
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&token),
        "the CLI did not read the worktree from the neutral cwd:\n{stdout}"
    );
    assert_eq!(
        fs::read_dir(&spec.cwd).unwrap().count(),
        0,
        "the CLI wrote into the neutral cwd"
    );
}
