//! Optimize… integration tests over a fake `claude` executable (ts-0448-az; 0.11; notes 24, 27 and 28).
//!
//! Checks:
//! - The launch line holds no write tool and no Bash (with and without `web_search`).
//! - The repo folder and the SQLite store of runs are unchanged after running Optimize.
//! - Valid JSON options parse with effort, saving, risk and sources.
//! - An answer that does not match the checked shape returns `OptimizeEnd::InvalidAnswer`.
//! - With `no_spend_cap: true` and a repo budget set, `--max-budget-usd <repo_budget>` is still passed and a budget
//!   stop ends with `OptimizeEnd::StoppedAtBudget` matching the repo budget.
//! - With `no_spend_cap: true` and no repo budget, `--max-budget-usd` is omitted.
//! - With `no_time_limit: true`, a short entry timeout does not kill the agent; cancelling stops it.

use collide_core::agent_layers::{AgentInputs, AgentView, agent_layers};
use collide_core::optimize::{OptimizeEnd, OptimizeOutcome};
use collide_core::owner::RunScope;
use collide_core::settings::ConfigFile;
use collide_host::base_env::{BaseEnvironment, EnvSource};
use collide_host::clock::{Clock, Reading};
use collide_host::optimize_runner::{
    OptimizeHost, OptimizePlan, OptimizeRegistry, build_step_facts, run_optimize,
};
use collide_host::run_store::RunFilter;
use collide_host::secret_store::MemorySecretStore;
use collide_host::store::Store;
use collide_host::tool_calls::ToolCallRow;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("collide-opt-{name}-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes an executable fake `claude` script that records its argv to `argv_log`, reads stdin, and emits `stdout`.
fn write_fake_claude(bin_dir: &Path, argv_log: &Path, body: &str) -> PathBuf {
    let path = bin_dir.join("claude");
    let script = format!(
        "#!/bin/sh\n\
         : > \"{argv}\"\n\
         for a in \"$@\"; do printf '%s\\n' \"$a\" >> \"{argv}\"; done\n\
         cat >/dev/null\n\
         {body}\n",
        argv = argv_log.display()
    );
    fs::write(&path, script).unwrap();
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&path, perms).unwrap();
    path
}

fn value_after(argv: &[String], flag: &str) -> Option<String> {
    argv.iter()
        .position(|a| a == flag)
        .and_then(|i| argv.get(i + 1))
        .cloned()
}

fn read_argv(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

fn resolved_agent(repo_budget: Option<f64>, timeout_s: Option<u64>) -> AgentView {
    let mut user = ConfigFile::default();
    if let Some(t) = timeout_s {
        user.ask.timeout_s = Some(t);
    }
    let mut repo = ConfigFile::default();
    repo.ask.budget_usd = repo_budget;
    let layers = agent_layers(&AgentInputs {
        user: &user,
        user_board: &user,
        repo: &repo,
    });
    layers.agents.into_iter().next().unwrap()
}

fn make_host(root: &Path, bin_dir: &Path) -> OptimizeHost {
    let base_path = format!("{}:/usr/bin:/bin", bin_dir.display());
    let base = BaseEnvironment {
        vars: BTreeMap::from([
            ("PATH".to_string(), base_path),
            ("HOME".to_string(), root.display().to_string()),
        ]),
        source: EnvSource::LoginShell {
            shell: "/bin/sh".into(),
        },
        captured_at: Reading {
            clock: Clock::Wall,
            nanos: 0,
        },
    };
    OptimizeHost {
        secrets: Arc::new(MemorySecretStore::default()),
        base: Arc::new(move || Some(base.clone())),
        home: Some(root.to_path_buf()),
        optimizes_dir: root.join("optimizes"),
        log: Arc::new(|_| {}),
    }
}

fn make_plan(root: &Path, repo: &Path, agent: AgentView, no_spend_cap: bool, no_time_limit: bool, web_search: bool) -> OptimizePlan {
    let calls = vec![ToolCallRow {
        phase: "implement".into(),
        call_id: "c1".into(),
        tool: Some("Bash".into()),
        command: Some("cargo test".into()),
        started_ms: 1000,
        ended_ms: Some(81_000),
        failed: false,
        refused: false,
    }];
    let (facts, prompt) = build_step_facts("r-1", Some("implement"), "Bash · cargo", Some("Bash"), &calls, &[]);
    let _ = root;
    OptimizePlan {
        optimize_id: "opt-test-1".into(),
        board: "b-test".into(),
        board_root: repo.to_path_buf(),
        run: "r-1".into(),
        phase: Some("implement".into()),
        step: "Bash · cargo".into(),
        facts,
        prompt,
        agent,
        no_spend_cap,
        no_time_limit,
        web_search,
    }
}

fn run_one(host: &OptimizeHost, plan: &OptimizePlan) -> OptimizeOutcome {
    let reg = OptimizeRegistry::default();
    let live = reg.admit(&plan.optimize_id, 1).unwrap();
    let out = run_optimize(host, &live, plan);
    reg.finish(&plan.optimize_id);
    out
}

fn snapshot_dir(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut items = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        let bytes = fs::read(entry.path()).unwrap();
        items.push((name, bytes));
    }
    items.sort();
    items
}

#[test]
fn fake_agent_returns_checked_options_without_modifying_repo_or_store() {
    let root = temp_dir("valid");
    let repo = root.join("repo");
    let bin = root.join("bin");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::write(repo.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    let before_repo = snapshot_dir(&repo);

    // Create a store and capture its exact contents before Optimize runs.
    let store_path = root.join("store.db");
    let store = Store::open(&store_path).unwrap();
    let before_events = store.events_since(0).unwrap();
    let filter = RunFilter {
        board: None,
        task: None,
        scope: RunScope::All,
        before: None,
        limit: 100,
    };
    let before_runs = store.runs(&filter).unwrap();

    let answer_json = r#"{"summary":"Targeted tests save rebuilds.","options":[{"id":"opt-1","title":"Run targeted tests","how":"Use cargo test --test <name> in Build.","effort":"Small","saving":"about 4 min","risk":"Full suite runs in Review.","sources":["https://doc.rust-lang.org/cargo/commands/cargo-test.html"]}],"sources":["https://doc.rust-lang.org/cargo/commands/cargo-test.html"]}"#;
    let result_line = serde_json::json!({
        "type": "result",
        "subtype": "success",
        "is_error": false,
        "result": answer_json,
        "total_cost_usd": 0.08,
        "usage": { "input_tokens": 100, "output_tokens": 50 }
    });
    let argv_log = root.join("argv.txt");
    write_fake_claude(
        &bin,
        &argv_log,
        &format!("printf '%s\\n' '{}'", result_line.to_string().replace('\'', "'\\''")),
    );

    let host = make_host(&root, &bin);
    let plan = make_plan(&root, &repo, resolved_agent(None, Some(30)), false, false, true);
    let outcome = run_one(&host, &plan);

    let argv = read_argv(&argv_log);
    assert_eq!(value_after(&argv, "--tools").as_deref(), Some("Read,Grep,Glob,WebSearch"));
    assert_eq!(value_after(&argv, "--allowedTools").as_deref(), Some("Read,Grep,Glob,WebSearch"));
    assert!(argv.iter().any(|a| a == "--restricted"));
    assert!(argv.iter().any(|a| a == "--no-session-persistence"));
    assert_eq!(value_after(&argv, "--max-budget-usd").as_deref(), Some("0.5"));
    assert!(argv.iter().any(|a| a == "--strict-mcp-config"));
    assert!(value_after(&argv, "--mcp-config").is_some_and(|p| p.ends_with("/mcp.json")));
    let tools = value_after(&argv, "--tools").unwrap();
    for forbidden in ["Bash", "Edit", "Write", "NotebookEdit"] {
        assert!(!tools.contains(forbidden), "{forbidden} leaked into --tools: {tools}");
    }

    match outcome.end {
        OptimizeEnd::Finished { answer } => {
            assert_eq!(answer.options.len(), 1);
            assert_eq!(answer.options[0].effort, "Small");
            assert_eq!(answer.options[0].saving, "about 4 min");
            assert_eq!(answer.options[0].risk, "Full suite runs in Review.");
            assert_eq!(
                answer.options[0].sources,
                vec!["https://doc.rust-lang.org/cargo/commands/cargo-test.html"]
            );
        }
        other => panic!("expected Finished, got {other:?}"),
    }

    assert_eq!(snapshot_dir(&repo), before_repo, "repo must stay unchanged");
    assert_eq!(store.events_since(0).unwrap(), before_events, "store events must stay unchanged");
    assert_eq!(store.runs(&filter).unwrap(), before_runs, "store runs must stay unchanged");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn invalid_answer_is_reported_as_invalid_answer() {
    let root = temp_dir("invalid");
    let repo = root.join("repo");
    let bin = root.join("bin");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&bin).unwrap();

    let result_line = serde_json::json!({
        "type": "result",
        "subtype": "success",
        "is_error": false,
        "result": "Just run fewer tests, trust me.",
        "total_cost_usd": 0.02
    });
    let argv_log = root.join("argv.txt");
    write_fake_claude(
        &bin,
        &argv_log,
        &format!("printf '%s\\n' '{}'", result_line.to_string().replace('\'', "'\\''")),
    );

    let host = make_host(&root, &bin);
    let plan = make_plan(&root, &repo, resolved_agent(None, Some(30)), true, false, false);
    let outcome = run_one(&host, &plan);

    let argv = read_argv(&argv_log);
    assert_eq!(value_after(&argv, "--tools").as_deref(), Some("Read,Grep,Glob"));
    assert!(value_after(&argv, "--max-budget-usd").is_none());

    match outcome.end {
        OptimizeEnd::InvalidAnswer { problem, raw_text } => {
            assert!(problem.contains("schema"), "unexpected problem: {problem}");
            assert_eq!(raw_text, "Just run fewer tests, trust me.");
        }
        other => panic!("expected InvalidAnswer, got {other:?}"),
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn repo_budget_stops_optimize_even_with_no_spend_cap_on() {
    let root = temp_dir("budget");
    let repo = root.join("repo");
    let bin = root.join("bin");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&bin).unwrap();

    let result_line = serde_json::json!({
        "type": "result",
        "subtype": "error_max_budget_usd",
        "is_error": true,
        "result": "",
        "total_cost_usd": 0.25
    });
    let argv_log = root.join("argv.txt");
    write_fake_claude(
        &bin,
        &argv_log,
        &format!("printf '%s\\n' '{}'", result_line.to_string().replace('\'', "'\\''")),
    );

    let host = make_host(&root, &bin);
    let plan = make_plan(&root, &repo, resolved_agent(Some(0.25), Some(30)), true, true, true);
    let outcome = run_one(&host, &plan);

    let argv = read_argv(&argv_log);
    assert_eq!(value_after(&argv, "--max-budget-usd").as_deref(), Some("0.25"));
    assert!(outcome.budget_from_repo);
    assert_eq!(outcome.budget_usd, Some(0.25));
    match outcome.end {
        OptimizeEnd::StoppedAtBudget { budget } => {
            assert_eq!(budget.amount, 0.25);
            assert_eq!(budget.currency, "USD");
        }
        other => panic!("expected StoppedAtBudget, got {other:?}"),
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cancel_stops_a_running_agent_and_no_time_limit_bypasses_timeout() {
    let root = temp_dir("cancel");
    let repo = root.join("repo");
    let bin = root.join("bin");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&bin).unwrap();

    let argv_log = root.join("argv.txt");
    write_fake_claude(&bin, &argv_log, "sleep 30");

    let host = make_host(&root, &bin);
    let plan = make_plan(&root, &repo, resolved_agent(None, Some(1)), true, true, false);
    let reg = Arc::new(OptimizeRegistry::default());
    let live = reg.admit(&plan.optimize_id, 1).unwrap();
    let cancel_reg = reg.clone();
    let cancel_id = plan.optimize_id.clone();
    std::thread::spawn(move || {
        // Wait past the 1s entry timeout to prove no_time_limit prevents timing out.
        std::thread::sleep(Duration::from_millis(1300));
        cancel_reg.cancel(&cancel_id);
    });
    let outcome = run_optimize(&host, &live, &plan);
    assert!(matches!(outcome.end, OptimizeEnd::Cancelled {}));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn build_step_facts_keeps_specific_bash_row_isolated_from_other_bash_rows() {
    let calls = vec![
        ToolCallRow {
            phase: "implement".into(),
            call_id: "c1".into(),
            tool: Some("Bash".into()),
            command: Some("cargo test".into()),
            started_ms: 1000,
            ended_ms: Some(11_000),
            failed: false,
            refused: false,
        },
        ToolCallRow {
            phase: "implement".into(),
            call_id: "c2".into(),
            tool: Some("Bash".into()),
            command: Some("pnpm test".into()),
            started_ms: 12_000,
            ended_ms: Some(15_000),
            failed: true,
            refused: false,
        },
    ];
    let (facts, prompt) =
        build_step_facts("r-1", Some("implement"), "Bash · cargo", Some("Bash"), &calls, &[]);
    assert!(
        facts.contains("1 call in r-1's phase implement, 10.0 s in all (76% of tool time), slowest 10.0 s, 0 errors."),
        "unexpected facts: {facts}"
    );
    assert!(prompt.contains("- cargo test"), "missing cargo command: {prompt}");
    assert!(!prompt.contains("pnpm"), "pnpm row leaked into cargo prompt: {prompt}");
}

#[test]
fn build_step_facts_keeps_uncommanded_bash_row_isolated_from_named_bash_rows() {
    let calls = vec![
        ToolCallRow {
            phase: "implement".into(),
            call_id: "c1".into(),
            tool: Some("Bash".into()),
            command: None,
            started_ms: 1000,
            ended_ms: Some(5_000),
            failed: false,
            refused: false,
        },
        ToolCallRow {
            phase: "implement".into(),
            call_id: "c2".into(),
            tool: Some("Bash".into()),
            command: Some("cargo test".into()),
            started_ms: 6_000,
            ended_ms: Some(16_000),
            failed: true,
            refused: false,
        },
    ];
    let (facts, prompt) =
        build_step_facts("r-1", Some("implement"), "Bash", Some("Bash"), &calls, &[]);
    assert!(
        facts.contains("1 call in r-1's phase implement, 4.0 s in all (28% of tool time), slowest 4.0 s, 0 errors."),
        "unexpected facts: {facts}"
    );
    assert!(!prompt.contains("cargo"), "named Bash row leaked into uncommanded Bash prompt: {prompt}");
    assert!(!facts.contains("cargo"), "named Bash row leaked into uncommanded Bash facts: {facts}");
}
