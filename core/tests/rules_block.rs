//! The run's rules in the prompt (ts-0256-jw; 0.3, How a Claude run is guarded; Stage 3e, "The run's rules in the
//! prompt"): a short block, made from the run's sandbox plan alone, that tells the agent where it may write, which
//! hosts it may reach, which commands are blocked and what to do instead, and which tests to run where.

use collide_core::guard_mode::GuardMode;
use collide_core::never_list::NEVER_LIST;
use collide_core::rules_block::{RULES_BLOCK_HEADER, RULES_BLOCK_MAX_CHARS, rules_block};
use collide_core::sandbox_plan::{SandboxPlan, ToolchainWrites, WriteKind};
use collide_core::testing::sample_sandbox_plan;
use std::path::PathBuf;

/// A plan with paths as long as a real one's: a board's cache, two lock folders, two extra write paths and three hosts.
fn plan(mode: GuardMode) -> SandboxPlan {
    let mut plan = sample_sandbox_plan();
    plan.mode = mode;
    plan.worktree =
        PathBuf::from("/private/var/collide/workspaces/run-0042-quick-board-3/worktree");
    plan.git_dir = PathBuf::from("/private/var/projects/some-repository-name/.git");
    plan.worktree_name = "run-0042-quick-board-3".into();
    plan.run_temp = PathBuf::from("/private/var/collide/runs/run-0042-quick-board-3/tmp");
    plan.toolchain = Some(ToolchainWrites {
        cache: PathBuf::from("/private/var/collide/toolchains/board-3"),
        lock_folders: vec![
            PathBuf::from("/private/tmp/pnpm-lock-0001"),
            PathBuf::from("/private/tmp/pnpm-lock-0002"),
        ],
    });
    plan.write_paths = vec!["/private/tmp/cdt-**".into(), "/srv/board-extra/out".into()];
    plan.hosts = vec![
        "crates.io".into(),
        "registry.npmjs.org".into(),
        "static.crates.io".into(),
    ];
    plan
}

/// The backticked spans of the block's line that starts with `label`.
fn spans_of(block: &str, label: &str) -> Vec<String> {
    let line = block
        .lines()
        .find(|line| line.starts_with(label))
        .unwrap_or_else(|| panic!("no `{label}` line in\n{block}"));
    line.split('`')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

fn sorted(mut items: Vec<String>) -> Vec<String> {
    items.sort();
    items
}

#[test]
fn the_block_holds_the_worktree_the_run_temp_the_extra_write_paths_and_each_allowed_host() {
    let block = rules_block(&plan(GuardMode::Contained));
    assert!(block.starts_with(RULES_BLOCK_HEADER), "{block}");
    for part in [
        "/private/var/collide/workspaces/run-0042-quick-board-3/worktree",
        "/private/var/collide/runs/run-0042-quick-board-3/tmp",
        "/private/var/collide/toolchains/board-3",
        "/private/tmp/cdt-**",
        "/srv/board-extra/out",
        "crates.io",
        "registry.npmjs.org",
        "static.crates.io",
    ] {
        assert!(block.contains(part), "`{part}` missing from\n{block}");
    }
}

#[test]
fn the_writable_line_holds_every_place_the_plan_lets_the_run_write_and_no_other_path_is_named() {
    let plan = plan(GuardMode::Contained);
    let block = rules_block(&plan);
    let wanted: Vec<String> = plan
        .writable()
        .iter()
        .map(|entry| entry.path.to_string_lossy().into_owned())
        .collect();
    assert_eq!(sorted(spans_of(&block, "- Writable:")), sorted(wanted));
    let other_paths: Vec<String> = block
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|span| span.starts_with('/'))
        .map(String::from)
        .collect();
    assert_eq!(
        other_paths,
        spans_of(&block, "- Writable:"),
        "a path outside the writable line"
    );
}

#[test]
fn a_run_with_no_board_has_no_cache_and_the_block_does_not_name_one() {
    let mut plan = plan(GuardMode::Contained);
    plan.toolchain = None;
    let block = rules_block(&plan);
    assert!(!block.contains("toolchain cache"), "{block}");
    assert!(!block.contains("pnpm-lock"), "{block}");
}

#[test]
fn the_hosts_line_holds_exactly_the_plans_hosts_and_says_so_when_there_are_none() {
    let plan = plan(GuardMode::Contained);
    let block = rules_block(&plan);
    assert_eq!(
        sorted(spans_of(&block, "- Hosts:")),
        sorted(plan.hosts.clone())
    );
    let mut none = plan;
    none.hosts.clear();
    let block = rules_block(&none);
    assert!(spans_of(&block, "- Hosts:").is_empty());
    assert!(block.contains("no host"), "{block}");
}

#[test]
fn the_blocked_line_names_the_never_lists_commands_and_what_to_do_instead() {
    let block = rules_block(&plan(GuardMode::Contained));
    let blocked = spans_of(&block, "- Blocked:");
    for command in [
        "git push",
        "git send-pack",
        "npm publish",
        "docker push",
        "git branch -D",
    ] {
        assert!(
            blocked.iter().any(|span| span == command),
            "{command} in {blocked:?}"
        );
    }
    // `gh` and `kubectl` have too many entries to list: each is one phrase.
    assert!(
        !blocked.iter().any(|span| span.starts_with("gh ")),
        "{blocked:?}"
    );
    assert!(blocked.iter().any(|span| span == "gh"), "{blocked:?}");
    assert!(blocked.iter().any(|span| span == "kubectl"), "{blocked:?}");
    assert!(
        block.contains("Commit locally; Collide merges your branch when the person accepts it."),
        "{block}"
    );
}

#[test]
fn every_entry_of_the_never_list_is_listed_or_covered_by_its_program() {
    let block = rules_block(&plan(GuardMode::Contained));
    let blocked = spans_of(&block, "- Blocked:");
    for entry in NEVER_LIST {
        let shown = entry.to_string();
        assert!(
            blocked.contains(&shown) || blocked.iter().any(|span| span == entry.program),
            "`{shown}` is neither listed nor covered in {blocked:?}"
        );
    }
}

#[test]
fn contained_says_commands_run_without_asking_and_ask_everything_says_each_one_asks() {
    let contained = rules_block(&plan(GuardMode::Contained));
    let ask = rules_block(&plan(GuardMode::AskEverything));
    let asking = |block: &str| {
        block
            .lines()
            .find(|line| line.starts_with("- Asking:"))
            .expect("an asking line")
            .to_string()
    };
    assert!(
        asking(&contained).contains("run without asking"),
        "{}",
        asking(&contained)
    );
    assert!(
        asking(&ask).contains("each command asks the person before it runs"),
        "{}",
        asking(&ask)
    );
    assert!(asking(&ask).contains("each edit"), "{}", asking(&ask));
    assert_ne!(contained, ask);
}

#[test]
fn the_tests_line_sends_the_fast_suites_to_the_sandbox_and_the_full_suite_to_the_boards_check() {
    for mode in GuardMode::ALL {
        let block = rules_block(&plan(mode));
        let line = block
            .lines()
            .find(|line| line.starts_with("- Tests:"))
            .expect("a tests line");
        for part in [
            "fast suites",
            "builds and unit tests",
            "board's check",
            "outside your sandbox",
            "the way CI runs it",
            "do not run it",
            "browser suites",
            "list processes",
            "open a terminal",
            "fixed folder under /tmp",
        ] {
            assert!(line.contains(part), "`{part}` missing from {line}");
        }
    }
}

#[test]
fn the_same_plan_gives_the_same_text() {
    assert_eq!(
        rules_block(&plan(GuardMode::Contained)),
        rules_block(&plan(GuardMode::Contained))
    );
}

#[test]
fn the_block_of_a_realistic_plan_is_under_the_fixed_length() {
    for mode in GuardMode::ALL {
        let length = rules_block(&plan(mode)).chars().count();
        assert!(
            length <= RULES_BLOCK_MAX_CHARS,
            "{mode:?}: {length} characters, the limit is {RULES_BLOCK_MAX_CHARS}"
        );
    }
}

#[test]
fn the_block_names_none_of_the_places_the_run_is_kept_out_of() {
    let plan = plan(GuardMode::Contained);
    let block = rules_block(&plan);
    for (what, path) in [
        ("home", &plan.home),
        ("token file", &plan.token_file),
        ("daemon socket", &plan.daemon_socket),
        ("guard hook", &plan.guard_hook),
    ] {
        let text = path.to_string_lossy();
        assert!(
            !block.contains(text.as_ref()),
            "the {what} `{text}` is in\n{block}"
        );
    }
}

#[test]
fn writable_lists_the_worktree_first_then_the_temp_folder_then_git_then_the_boards_places() {
    let kinds: Vec<WriteKind> = plan(GuardMode::Contained)
        .writable()
        .iter()
        .map(|entry| entry.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            WriteKind::Worktree,
            WriteKind::RunTemp,
            WriteKind::Git,
            WriteKind::Git,
            WriteKind::Git,
            WriteKind::Git,
            WriteKind::Git,
            WriteKind::Git,
            WriteKind::ToolchainCache,
            WriteKind::ToolchainLock,
            WriteKind::ToolchainLock,
            WriteKind::Extra,
            WriteKind::Extra,
        ]
    );
}
