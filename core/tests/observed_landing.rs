//! Pure unit tests for `landing: observed`, `protectedPaths` range matching, and Queue items (ts-0371-an).

#[allow(dead_code)]
mod common;

use collide_core::engine::{
    LandedBy, ObservedBranch, matching_protected_paths, observe_landing, protected_paths_globs,
};
use collide_core::owner::{AnswerKind, QueueKind};
use collide_core::pack::PackManifest;
use collide_core::state::RunState;
use collide_core::yaml::load_yaml;
use common::a_run;
use std::collections::BTreeMap;

fn pack(extra: &str) -> PackManifest {
    load_yaml(
        format!("apiVersion: v1\nname: test\n{extra}").as_bytes(),
        "pack.yaml",
    )
    .unwrap()
}

fn ended_run() -> collide_core::domain::Run {
    let mut run = a_run();
    run.state = RunState::Ended {
        outcome: "closed".to_string().try_into().unwrap(),
    };
    run
}

fn branch(
    name: &str,
    task: Option<&str>,
    landed: Option<LandedBy>,
    changed_files: &[&str],
) -> ObservedBranch {
    ObservedBranch {
        branch: name.to_string(),
        task: task.map(str::to_string),
        landed,
        changed_files: changed_files.iter().map(|s| (*s).to_string()).collect(),
        uncommitted_files: Vec::new(),
        unlanded_commits: if landed.is_none() { 2 } else { 0 },
        size: if landed.is_none() {
            "2 commits, 1 file changed".to_string()
        } else {
            String::new()
        },
    }
}

#[test]
fn protected_paths_globs_includes_both_review_and_phase_end_forms() {
    let packs = BTreeMap::from([
        (
            "a".to_string(),
            pack("protectedPaths: [\"config/**\", \"Makefile\"]\n"),
        ),
        (
            "b".to_string(),
            pack("protectedPaths: { paths: [\"scripts/**\", \"Makefile\"], at: phase-end }\n"),
        ),
    ]);
    assert_eq!(
        protected_paths_globs(&packs),
        vec!["Makefile", "config/**", "scripts/**"]
    );
    assert_eq!(
        matching_protected_paths(
            &[
                "src/lib.rs".to_string(),
                "config/app.toml".to_string(),
                "scripts/release.sh".to_string(),
            ],
            &protected_paths_globs(&packs),
        ),
        vec!["config/app.toml", "scripts/release.sh"]
    );
}

#[test]
fn landed_by_allows_reap_only_for_non_inferred_rules() {
    assert!(LandedBy::Ancestry.allows_reap());
    assert!(LandedBy::Patch.allows_reap());
    assert!(!LandedBy::Inferred.allows_reap());
}

#[test]
fn merged_range_touching_protected_paths_raises_acknowledge_item() {
    let run = ended_run();
    let branches = vec![
        branch(
            "feat/ok",
            Some("ts-0001"),
            Some(LandedBy::Ancestry),
            &["src/main.rs"],
        ),
        branch(
            "feat/prot",
            Some("ts-0002"),
            Some(LandedBy::Inferred),
            &["src/main.rs", "scripts/deploy.sh"],
        ),
    ];
    let result = observe_landing(&run, &branches, &["scripts/**".to_string()], 1_000);
    assert_eq!(result.landed_tasks.len(), 2);
    assert_eq!(result.landed_tasks[0].by, LandedBy::Ancestry);
    assert!(result.landed_tasks[0].protected_paths.is_empty());
    assert_eq!(result.landed_tasks[1].by, LandedBy::Inferred);
    assert_eq!(result.landed_tasks[1].protected_paths, vec!["scripts/deploy.sh"]);
    assert!(result.unknown_merges.is_empty());

    assert_eq!(result.queue_items.len(), 1);
    let item = &result.queue_items[0];
    assert_eq!(item.kind, QueueKind::Acknowledge);
    assert_eq!(item.task.as_deref(), Some("ts-0002"));
    assert_eq!(item.detail.as_deref(), Some("scripts/deploy.sh"));
    assert!(item.title.contains("feat/prot"), "{}", item.title);
    assert!(item.title.contains("inferred"), "{}", item.title);
    assert_eq!(
        item.answers,
        vec![AnswerKind::Acknowledge, AnswerKind::Dismiss]
    );
}

#[test]
fn unknown_task_merge_lands_no_task_but_still_checks_protected_paths() {
    let run = ended_run();
    let branches = vec![branch(
        "agent/mystery",
        None,
        Some(LandedBy::Patch),
        &[".agents/rule.md"],
    )];
    let result = observe_landing(&run, &branches, &[".agents/**".to_string()], 2_000);
    assert!(result.landed_tasks.is_empty());
    assert_eq!(result.unknown_merges.len(), 1);
    assert_eq!(result.unknown_merges[0].branch, "agent/mystery");
    assert_eq!(result.queue_items.len(), 1);
    assert_eq!(result.queue_items[0].kind, QueueKind::Acknowledge);
    assert_eq!(result.queue_items[0].task, None);
    assert_eq!(
        result.queue_items[0].detail.as_deref(),
        Some(".agents/rule.md")
    );
}

#[test]
fn terminal_run_with_unlanded_commits_or_uncommitted_files_raises_queue_item() {
    let mut dirty_landed = branch(
        "feat/dirty",
        Some("ts-0003"),
        Some(LandedBy::Ancestry),
        &["src/a.rs"],
    );
    dirty_landed.uncommitted_files = vec!["wip.txt".to_string()];
    dirty_landed.size = "1 uncommitted file".to_string();

    let unlanded = branch("feat/never", Some("ts-0004"), None, &[]);
    let branches = vec![dirty_landed, unlanded];

    for state in [
        RunState::Ended {
            outcome: "closed".to_string().try_into().unwrap(),
        },
        RunState::Failed {},
        RunState::Stopped {},
    ] {
        let mut run = ended_run();
        run.state = state;
        let result = observe_landing(&run, &branches, &[], 3_000);
        assert_eq!(result.queue_items.len(), 1);
        let item = &result.queue_items[0];
        assert_eq!(item.kind, QueueKind::Conflict);
        let detail = item.detail.as_deref().unwrap();
        assert!(detail.contains("feat/dirty"), "{detail}");
        assert!(detail.contains("wip.txt"), "{detail}");
        assert!(detail.contains("1 uncommitted file"), "{detail}");
        assert!(detail.contains("feat/never"), "{detail}");
        assert!(detail.contains("2 unlanded commits"), "{detail}");
        assert!(detail.contains("2 commits, 1 file changed"), "{detail}");
        assert_eq!(
            item.answers,
            vec![
                AnswerKind::Reprompt,
                AnswerKind::Accept,
                AnswerKind::Discard,
                AnswerKind::Dismiss,
            ]
        );
    }

    // While the run is still running, unlanded work does not raise the terminal Queue item.
    let mut running = ended_run();
    running.state = RunState::Running {};
    let result = observe_landing(&running, &branches, &[], 3_000);
    assert!(result.queue_items.is_empty());
}
