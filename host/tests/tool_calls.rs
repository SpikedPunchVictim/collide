//! `run.calls` (ts-0403-bm): a fixture run with known answers for each filter, the command's reduction and the time a
//! run of 5,000 calls takes. Real SQLite files in a test folder.

use collide_core::agent::{AgentEvent, RefusalCause, ToolKind};
use collide_core::owner::{RunCallResult, RunCallsParams, RunCallsResult};
use collide_host::store::Store;
use collide_host::tool_calls::{answer, reduce_command};
use serde_json::json;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// A folder of the test's own, removed when it ends. No socket goes in it, so it need not be under `/tmp`.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("cdt-calls-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn store(root: &Folder) -> Store {
    Store::open(&root.0.join("store")).unwrap()
}

fn start(id: &str, tool: &str, command: Option<&str>) -> AgentEvent {
    AgentEvent::ToolCall {
        id: id.into(),
        tool: Some(tool.into()),
        kind: match command {
            Some(_) => ToolKind::Execute,
            None => ToolKind::Read,
        },
        input: command.map(|command| json!({ "command": command })),
    }
}

fn end(id: &str, failed: bool) -> AgentEvent {
    AgentEvent::ToolResultSize {
        tool_call_id: id.into(),
        bytes: 1,
        failed,
        oversized: false,
    }
}

fn record(store: &Store, phase: &str, events: &[(i64, AgentEvent)]) {
    let timed: Vec<_> = events.iter().map(|(ms, event)| (*ms, event)).collect();
    store.record_agent_events("r1", phase, &timed).unwrap();
}

/// `a` 1000-5000 and `b` 2000-3000 run in parallel; `c` 8000-8500 fails; `d` 9000-9100 is refused; `e` has no result;
/// `f` 20000-26000 is in the check phase.
fn fixture(root: &Folder) -> Store {
    let store = store(root);
    record(
        &store,
        "build",
        &[
            (1000, start("a", "Bash", Some("cargo test --release"))),
            (2000, start("b", "Read", None)),
            (3000, end("b", false)),
            (5000, end("a", false)),
            (8000, start("c", "Bash", Some("git status"))),
            (8500, end("c", true)),
            (9000, start("d", "Bash", Some("rm -rf out"))),
            (
                9100,
                AgentEvent::ToolRefused {
                    id: "d".into(),
                    cause: RefusalCause::Hook,
                    rule: None,
                },
            ),
            (9100, end("d", true)),
            (10_000, start("e", "Read", None)),
        ],
    );
    record(
        &store,
        "check",
        &[
            (20_000, start("f", "Read", None)),
            (26_000, end("f", false)),
        ],
    );
    store
}

fn all() -> RunCallsParams {
    RunCallsParams {
        run: "r1".into(),
        phase: None,
        tool: None,
        min_duration_ms: None,
        from_ms: None,
        to_ms: None,
    }
}

fn ask(store: &Store, params: RunCallsParams) -> RunCallsResult {
    answer(&params, store.tool_calls(&params.run).unwrap(), &[])
}

fn ids(result: &RunCallsResult) -> String {
    result.calls.iter().map(|c| c.call_id.as_str()).collect()
}

#[test]
fn every_call_has_its_times_result_and_reduced_command_and_the_two_totals_differ() {
    let root = Folder::new("totals");
    let found = ask(&fixture(&root), all());
    assert_eq!(ids(&found), "abcdef");
    // a 4000 + b 1000 + c 500 + d 100 + f 6000, and b runs inside a.
    assert_eq!(
        (found.summed_ms, found.wall_ms, found.untimed),
        (11_600, 10_600, 1)
    );
    let a = &found.calls[0];
    assert_eq!(a.command.as_deref(), Some("cargo test --release"));
    assert_eq!(
        (a.started_ms, a.ended_ms, a.duration_ms),
        (1000, Some(5000), Some(4000))
    );
    let results: Vec<_> = found.calls.iter().map(|call| call.result).collect();
    use RunCallResult::{Failed, Ok, Refused};
    assert_eq!(
        results,
        [
            Some(Ok),
            Some(Ok),
            Some(Failed),
            Some(Refused),
            None,
            Some(Ok)
        ]
    );
}

#[test]
fn a_run_is_cut_by_phase_and_by_tool() {
    let root = Folder::new("cut");
    let store = fixture(&root);
    let check = ask(
        &store,
        RunCallsParams {
            phase: Some("check".into()),
            ..all()
        },
    );
    assert_eq!((ids(&check), check.summed_ms), ("f".into(), 6000));
    let bash = ask(
        &store,
        RunCallsParams {
            tool: Some("Bash".into()),
            ..all()
        },
    );
    assert_eq!((ids(&bash), bash.summed_ms), ("acd".into(), 4600));
}

#[test]
fn the_minimum_duration_is_of_the_whole_call() {
    let root = Folder::new("min");
    let found = ask(
        &fixture(&root),
        RunCallsParams {
            min_duration_ms: Some(1000),
            // Only 500 ms of `a` is inside, and it is 4000 ms long.
            from_ms: Some(4500),
            ..all()
        },
    );
    assert_eq!((ids(&found), found.summed_ms), ("af".into(), 6500));
}

#[test]
fn a_call_that_overlaps_the_window_counts_with_only_its_time_inside() {
    let root = Folder::new("window");
    let found = ask(
        &fixture(&root),
        RunCallsParams {
            from_ms: Some(2500),
            to_ms: Some(8200),
            ..all()
        },
    );
    assert_eq!(ids(&found), "abc");
    // a 2500-5000, b 2500-3000, c 8000-8200.
    assert_eq!((found.summed_ms, found.wall_ms), (3200, 2700));
    assert_eq!(found.calls[0].counted_ms, Some(2500));
    assert_eq!(found.calls[0].duration_ms, Some(4000));
}

#[test]
fn a_command_keeps_no_value() {
    for (line, kept) in [
        ("cargo test -p collide-host", Some("cargo test -p")),
        (
            "/usr/bin/git commit -m \"SECRET -x\"",
            Some("git commit -m"),
        ),
        ("cd /a/b && TOKEN='s e' pnpm test", Some("pnpm test")),
        (
            "curl --header=SECRET -pSECRET https://x",
            Some("curl --header"),
        ),
        ("psql postgres://u:SECRET@h/db", Some("psql")),
        ("echo 'SECRET' | wc -l", Some("echo; wc -l")),
        ("A=`printf SECRET x` ls", Some("printf")),
        (
            r#"git commit -m "say \"hi\" --hunter2 now""#,
            Some("git commit -m"),
        ),
        ("$TOOL run", None),
        ("", None),
    ] {
        assert_eq!(reduce_command(line).as_deref(), kept, "{line}");
    }
}

#[test]
fn a_line_of_several_commands_names_each_in_order() {
    for (line, kept) in [
        (
            "sed -i '' 's/a/b/' x.ts; pnpm typecheck 2>&1 | grep -E \"^ |error\"; cd ..; pnpm test",
            "sed -i; pnpm typecheck; grep -E; pnpm test",
        ),
        ("cargo test -p a && cargo test -p b", "cargo test -p"),
        ("(cd app && npx vitest run) || exit 1", "npx vitest; exit"),
        (
            "for f in secret other; do wc -l $f; done > out.txt",
            "wc -l",
        ),
        ("if ! grep -q 'x' y; then make all; fi", "grep -q; make all"),
        ("cargo build \\\n  --release", "cargo build --release"),
        ("diff <(sort a) <(sort b)", "diff; sort a; sort b"),
    ] {
        assert_eq!(reduce_command(line).as_deref(), Some(kept), "{line}");
    }
}

#[test]
fn a_word_that_is_no_command_is_not_named_as_one() {
    for (line, kept) in [
        ("cat > hunter2 && ls", "cat; ls"),
        ("ls 2>&1 >| hunter2 hunter2", "ls"),
        (
            "cat <<'EOF' > f\nhunter2 x\n\"open\nEOF\npnpm test",
            "cat; pnpm test",
        ),
        (
            "cat <<-A <<B; ls\nhunter2\n\tA\nhunter2\nB\npwd",
            "cat; ls; pwd",
        ),
        ("cat <<< hunter2 hunter2; ls", "cat; ls"),
        ("# hunter2 x\nls # it's hunter2\npwd", "ls; pwd"),
        ("echo $(date) hunter2; ls", "echo; date; ls"),
        ("echo `date` hunter2; ls", "echo; date; ls"),
        ("KEYS=(hunter2 hunter2) ls; pwd", "pwd"),
        ("echo $((hunter2 << 2)) hunter2; ls", "echo; ls"),
        ("[[ a == b || hunter2 < c ]] && ls", "ls"),
        ("if [[ -n $a && hunter2 < c ]]; then ls; fi", "ls"),
        ("ls; case $x in hunter2) pwd;; hunter3) pwd;; esac", "ls"),
        (r"echo $'it\'s' hunter2; ls", "echo; ls"),
    ] {
        assert_eq!(reduce_command(line).as_deref(), Some(kept), "{line}");
    }
}

#[test]
fn a_run_of_5000_calls_answers_in_under_200_ms() {
    let root = Folder::new("big");
    let store = store(&root);
    let events: Vec<_> = (0..5000)
        .flat_map(|n: i64| {
            let id = format!("toolu_{n:024}");
            [
                (n * 10, start(&id, "Bash", Some("cargo test --release"))),
                (n * 10 + 25, end(&id, false)),
            ]
        })
        .collect();
    record(&store, "build", &events);
    let began = Instant::now();
    let found = ask(&store, all());
    let json = serde_json::to_vec(&found).unwrap();
    let took = began.elapsed();
    println!("5,000 calls: {took:?}, {} bytes", json.len());
    assert_eq!(found.calls.len(), 5000);
    assert!(took < Duration::from_millis(200), "{took:?}");
}
