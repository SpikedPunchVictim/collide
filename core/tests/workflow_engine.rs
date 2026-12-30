//! Stage 8 workflow engine tests (`ts-0318-dx`):
//! - Built-in `collide/quick` and `collide/review` workflows from `packs/collide/pack.yaml`;
//! - Full 7-row `review_loop::decide()` table and `evaluate_acceptance()` from
//!   `docs/REVIEW_STRATEGY_BEST_PRACTICES.md`;
//! - `Engine::preview` refusals (`accepts`, unknown implementation, missing adapter, unmet capability);
//! - `Engine::join_fanout` (waiting, all ended, partial failure);
//! - `check_read_only` (`HEAD` moved, files changed outside `phase_dir`, writes inside `phase_dir`);
//! - `Engine::adopt` round continuation and undeclared decision/human tokens;
//! - CEL `when:` evaluation on `on_end` ops (`outcome == "closed"`).

mod common;

use collide_core::adapter::{AgentAdapter, ConfigPath, ConfigRoot, PhaseFailure, PhaseOutcome};
use collide_core::domain::{
    AskHumanCause, CachedTask, PhaseInstance, PhaseRun, Provenance, TrustLevel,
};
use collide_core::engine::{
    Advance, Engine, EngineError, FanoutJoin, PhaseEnded, ReadOnlyViolation, RunRequest,
    WorkspaceSnapshot, changed_config_paths, check_protected_paths, check_read_only,
    eval_when_with_diff, eval_workflow_when, matching_point_bindings, path_glob_matches,
    protected_phase_end_globs,
};
use collide_core::item::Category;
use collide_core::non_empty::NonEmpty;
use collide_core::pack::{HookEntry, PackManifest};
use collide_core::points::Point;
use collide_core::ports::{ProviderError, TaskProvider};
use collide_core::provider::{
    ApplyParams, ApplyResult, GetParams, GetResult, InitializeParams, InitializeResult, ListParams,
    ListResult, PreviewResult, WatchParams, WatchResult,
};
use collide_core::resolve::ImplementationRef;
use collide_core::review_loop::{
    AcceptanceItem, AcceptanceStatus, CheckSummary, DiffScope, FindingDestination, FindingVerdict,
    ReviewAction, ReviewAskCause, ReviewBriefInput, ReviewChainState, ReviewFinding,
    ReviewRoundRecord, ReviewerParticipant, Severity, build_review_brief, decide,
    evaluate_acceptance, fast_fail_before_review,
};
use collide_core::state::{PhaseState, RunState};
use collide_core::steps::StepRun;
use collide_core::testing::{
    FakeAdapter, FakeHookRunner, FakeProvider, default_initialize, fake_task,
};
use collide_core::workflow::{Adoption, PhaseKind, Workflow};
use collide_core::yaml::load_yaml_file;
use common::MemoryLog;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

fn repo_path(rel: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(rel)
}

fn load_collide_pack() -> BTreeMap<String, PackManifest> {
    let manifest: PackManifest = load_yaml_file(&repo_path("packs/collide/pack.yaml")).unwrap();
    BTreeMap::from([("collide".to_string(), manifest)])
}

fn sample_cached_task(id: &str) -> CachedTask {
    CachedTask {
        source: "fake".into(),
        task: fake_task(id, "Implement feature", "todo", Category::Backlog),
        category: Category::Ready,
        provenance: Provenance {
            author: Some("owner".into()),
            trust: TrustLevel::Trusted,
        },
    }
}

#[test]
fn collide_quick_runs_start_ops_ends_done_and_runs_end_ops() {
    let packs = load_collide_pack();
    let quick = packs["collide"].workflows["quick"].clone();
    let provider = FakeProvider::new().with_task(fake_task(
        "fake-0001",
        "Quick task",
        "todo",
        Category::Backlog,
    ));
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };

    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0001")],
        workflow: "collide/quick".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    let preview = engine.preview(&req, &quick, &packs).unwrap();
    assert_eq!(
        preview.implementations.workspace,
        ImplementationRef::Builtin
    );
    assert_eq!(
        preview.implementations.integrate,
        Some(ImplementationRef::Pack {
            pack: "collide".into(),
            name: "merge-local".into()
        })
    );

    let (run, _) = engine
        .start_run(
            &req,
            &quick,
            &preview,
            &MemoryLog::default(),
            &default_initialize(),
        )
        .unwrap();
    assert_eq!(run.state, RunState::Running {});
    assert_eq!(run.rounds.get("build"), Some(&1));
    assert_eq!(provider.applied().len(), 1);
    assert_eq!(provider.applied()[0].op, "setStatus");

    let next = engine
        .advance(
            &quick,
            &run,
            &PhaseEnded {
                phase: "build".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: None,
            },
        )
        .unwrap();
    assert_eq!(
        next,
        Advance::Ended {
            outcome: NonEmpty::new("done").unwrap()
        }
    );

    let end_ops = engine
        .run_workflow_ops(
            "on_end",
            &quick.on_end,
            &run,
            Some("done"),
            &MemoryLog::default(),
            &default_initialize(),
        )
        .unwrap();
    assert_eq!(end_ops.len(), 1);
    assert_eq!(provider.applied().len(), 2);
}

#[test]
fn collide_review_loops_through_fix_to_round_two_and_gates_on_end_by_outcome() {
    let packs = load_collide_pack();
    let review = packs["collide"].workflows["review"].clone();
    let provider = FakeProvider::new().with_task(fake_task(
        "fake-0002",
        "Review task",
        "todo",
        Category::Backlog,
    ));
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };

    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0002")],
        workflow: "collide/review".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    let preview = engine.preview(&req, &review, &packs).unwrap();
    let (mut run, _) = engine
        .start_run(
            &req,
            &review,
            &preview,
            &MemoryLog::default(),
            &default_initialize(),
        )
        .unwrap();

    // build -> review (round 1)
    let step1 = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "build".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: None,
            },
        )
        .unwrap();
    assert_eq!(
        step1,
        Advance::Phase {
            name: "review".into(),
            round: 1
        }
    );
    run.rounds.insert("review".into(), 1);

    // review (round 1) -> adjudicate (round 1)
    let step2 = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "review".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: None,
            },
        )
        .unwrap();
    assert_eq!(
        step2,
        Advance::Phase {
            name: "adjudicate".into(),
            round: 1
        }
    );
    run.rounds.insert("adjudicate".into(), 1);

    // adjudicate (round 1) with token "fix" -> fix (round 1)
    let step3 = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "adjudicate".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: Some("fix".into()),
            },
        )
        .unwrap();
    assert_eq!(
        step3,
        Advance::Phase {
            name: "fix".into(),
            round: 1
        }
    );
    run.rounds.insert("fix".into(), 1);

    // fix -> review (round 2!)
    let step4 = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "fix".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: None,
            },
        )
        .unwrap();
    assert_eq!(
        step4,
        Advance::Phase {
            name: "review".into(),
            round: 2
        }
    );
    run.rounds.insert("review".into(), 2);

    // Undeclared token on adjudicate is refused naming the token.
    let bad = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "adjudicate".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: Some("bogus".into()),
            },
        )
        .unwrap_err();
    assert!(bad.to_string().contains("bogus"), "{bad}");

    // adjudicate tokens "ask_reversal" and "ask_budget" -> AskHuman with matching Decision token.
    for ask_token in ["ask_reversal", "ask_budget"] {
        let asked = engine
            .advance(
                &review,
                &run,
                &PhaseEnded {
                    phase: "adjudicate".into(),
                    round: 1,
                    outcome: PhaseOutcome::Ended,
                    token: Some(ask_token.into()),
                },
            )
            .unwrap();
        assert_eq!(
            asked,
            Advance::AskHuman {
                cause: AskHumanCause::Decision {
                    token: ask_token.into()
                }
            }
        );
    }

    // adjudicate "closing_fix" -> closing_fix; closing_fix "acceptance" -> acceptance.
    let closing = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "adjudicate".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: Some("closing_fix".into()),
            },
        )
        .unwrap();
    assert_eq!(
        closing,
        Advance::Phase {
            name: "closing_fix".into(),
            round: 1
        }
    );
    let to_accept = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "closing_fix".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: Some("acceptance".into()),
            },
        )
        .unwrap();
    assert_eq!(
        to_accept,
        Advance::Phase {
            name: "acceptance".into(),
            round: 1
        }
    );

    // Budget failure -> AskHuman { cause: Budget }.
    let budget = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "review".into(),
                round: 2,
                outcome: PhaseOutcome::Failed {
                    cause: PhaseFailure::Budget,
                },
                token: None,
            },
        )
        .unwrap();
    assert_eq!(
        budget,
        Advance::AskHuman {
            cause: AskHumanCause::Budget
        }
    );

    // acceptance ask tokens -> AskHuman; token "close" -> Ended { outcome: "closed" }.
    for ask_token in ["ask_acceptance", "ask_missing_criteria"] {
        let asked = engine
            .advance(
                &review,
                &run,
                &PhaseEnded {
                    phase: "acceptance".into(),
                    round: 1,
                    outcome: PhaseOutcome::Ended,
                    token: Some(ask_token.into()),
                },
            )
            .unwrap();
        assert_eq!(
            asked,
            Advance::AskHuman {
                cause: AskHumanCause::Decision {
                    token: ask_token.into()
                }
            }
        );
    }
    let closed = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "acceptance".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: Some("close".into()),
            },
        )
        .unwrap();
    assert_eq!(
        closed,
        Advance::Ended {
            outcome: NonEmpty::new("closed").unwrap()
        }
    );

    // `on_end` has `when: 'outcome == "closed"'`: skipped for "aborted", runs for "closed".
    let skipped = engine
        .run_workflow_ops(
            "on_end",
            &review.on_end,
            &run,
            Some("aborted"),
            &MemoryLog::default(),
            &default_initialize(),
        )
        .unwrap();
    assert!(skipped.is_empty());
    let applied = engine
        .run_workflow_ops(
            "on_end",
            &review.on_end,
            &run,
            Some("closed"),
            &MemoryLog::default(),
            &default_initialize(),
        )
        .unwrap();
    assert_eq!(applied.len(), 1);
}

#[test]
fn adopt_starts_at_named_phase_and_continues_round_numbering() {
    let packs = load_collide_pack();
    let review = packs["collide"].workflows["review"].clone();
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };

    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0003")],
        workflow: "collide/review".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: Some(Adoption {
            phase: "review".into(),
            round: 3,
        }),
        experiment: None,
        start_override: None,
    };
    let preview = engine.preview(&req, &review, &packs).unwrap();
    let run = engine.adopt(&req, &review, &preview).unwrap();
    assert_eq!(run.rounds.get("review"), Some(&3));
    // Re-entering `review` after `fix` goes to round 4.
    let next = engine
        .advance(
            &review,
            &run,
            &PhaseEnded {
                phase: "fix".into(),
                round: 1,
                outcome: PhaseOutcome::Ended,
                token: None,
            },
        )
        .unwrap();
    assert_eq!(
        next,
        Advance::Phase {
            name: "review".into(),
            round: 4
        }
    );
}

#[test]
fn preview_refuses_missing_accepts_field_and_unmet_capability() {
    let workflow: Workflow = serde_json::from_value(json!({
        "accepts": { "sources": ["plan"], "fields": ["epic"] },
        "phases": {
            "build": { "role": "demo/builder", "prompt": "build" }
        }
    }))
    .unwrap();
    let manifest: PackManifest = serde_json::from_value(json!({
        "apiVersion": "collide/v0",
        "name": "demo",
        "roles": {
            "builder": {
                "agent": "claude",
                "require": ["nonexistent_capability"]
            }
        }
    }))
    .unwrap();
    let packs = BTreeMap::from([("demo".into(), manifest)]);
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };
    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0004")],
        workflow: "demo/w".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    let errs = engine.preview(&req, &workflow, &packs).unwrap_err();
    let joined: String = errs
        .iter()
        .map(|e| e.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("source `fake`"), "{joined}");
    assert!(joined.contains("field `epic`"), "{joined}");
    assert!(joined.contains("nonexistent_capability"), "{joined}");
}

#[test]
fn fanout_join_tracks_waiting_ended_and_partial_failure() {
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let engine = Engine {
        adapters: BTreeMap::new(),
        hooks: &hooks,
        provider: &provider,
    };
    let mut phase = PhaseRun {
        run: "r1".into(),
        name: "review".into(),
        kind: PhaseKind::Fanout,
        round: 1,
        role: Some("reviewer".into()),
        instances: vec![
            PhaseInstance {
                id: "A".into(),
                model: Some("sonnet".into()),
                session_id: None,
                state: PhaseState::Ended {},
            },
            PhaseInstance {
                id: "B".into(),
                model: Some("sonnet".into()),
                session_id: None,
                state: PhaseState::Running {},
            },
        ],
        start_head: None,
        end_head: None,
        dir: "/tmp/p".into(),
        sandboxes: vec![],
        outputs: vec![],
        final_reports: vec![],
        gate_results: BTreeMap::new(),
        labels: vec![],
        ask_human: vec![],
    };
    assert_eq!(
        engine.join_fanout(&phase).unwrap(),
        FanoutJoin::Waiting {
            pending: vec!["B".into()]
        }
    );
    phase.instances[1].state = PhaseState::Failed { cause: None };
    assert_eq!(
        engine.join_fanout(&phase).unwrap(),
        FanoutJoin::Joined {
            ended: vec!["A".into()],
            failed: vec!["B".into()]
        }
    );
}

#[test]
fn read_only_check_allows_phase_dir_and_catches_head_and_file_edits() {
    let before = WorkspaceSnapshot {
        head: "abc123".into(),
        files: BTreeMap::from([("src/lib.rs".into(), "h1".into())]),
    };
    let mut same_plus_phase_dir = before.clone();
    same_plus_phase_dir
        .files
        .insert(".phase/findings.md".into(), "h2".into());
    assert_eq!(
        check_read_only(&before, &same_plus_phase_dir, ".phase"),
        Ok(())
    );

    let mut moved_head = before.clone();
    moved_head.head = "def456".into();
    assert_eq!(
        check_read_only(&before, &moved_head, ".phase"),
        Err(ReadOnlyViolation::HeadMoved {
            before: "abc123".into(),
            after: "def456".into()
        })
    );

    let mut edited = before.clone();
    edited.files.insert("src/lib.rs".into(), "h9".into());
    edited.files.insert("new.txt".into(), "h3".into());
    assert_eq!(
        check_read_only(&before, &edited, ".phase"),
        Err(ReadOnlyViolation::FilesChanged {
            paths: vec!["new.txt".into(), "src/lib.rs".into()]
        })
    );
}

#[test]
fn path_glob_matches_supports_star_question_and_globstar() {
    assert!(path_glob_matches(".claude/**", ".claude/settings.json"));
    assert!(path_glob_matches(".claude/**", ".claude/a/b/c.json"));
    assert!(!path_glob_matches(".claude/**", ".claudefoo/settings.json"));
    assert!(path_glob_matches("CLAUDE.md", "CLAUDE.md"));
    assert!(!path_glob_matches("CLAUDE.md", "sub/CLAUDE.md"));
    assert!(path_glob_matches("src/**/*.rs", "src/lib.rs"));
    assert!(path_glob_matches("src/**/*.rs", "src/a/b/c.rs"));
    assert!(!path_glob_matches("src/**/*.rs", "src/a/b.txt"));
    assert!(path_glob_matches("protected/*", "protected/secret.txt"));
    assert!(!path_glob_matches("protected/*", "protected/sub/secret.txt"));
    assert!(path_glob_matches("**/lock.json", "lock.json"));
    assert!(path_glob_matches("**/lock.json", "a/b/lock.json"));
    assert!(path_glob_matches("file?.txt", "file1.txt"));
    assert!(!path_glob_matches("file?.txt", "file12.txt"));
}

#[test]
fn protected_paths_check_allows_head_and_unrelated_edits_and_catches_matches() {
    let before = WorkspaceSnapshot {
        head: "abc123".into(),
        files: BTreeMap::from([
            ("src/lib.rs".into(), "h1".into()),
            ("protected/a.txt".into(), "p1".into()),
            ("protected/del.txt".into(), "p2".into()),
        ]),
    };
    let globs = vec!["protected/**".to_string(), "docs/arch.md".to_string()];

    // Clean: HEAD moved, unrelated file changed, file inside phase_dir changed.
    let mut clean = before.clone();
    clean.head = "def456".into();
    clean.files.insert("src/lib.rs".into(), "h2".into());
    clean.files.insert(".phase/notes.md".into(), "n1".into());
    assert_eq!(check_protected_paths(&before, &clean, ".phase", &globs), Ok(()));

    // Violation: modified, deleted, and newly added protected files.
    let mut dirty = clean;
    dirty.files.insert("protected/a.txt".into(), "p9".into());
    dirty.files.remove("protected/del.txt");
    dirty.files.insert("docs/arch.md".into(), "d1".into());
    assert_eq!(
        check_protected_paths(&before, &dirty, ".phase", &globs),
        Err(vec![
            "docs/arch.md".to_string(),
            "protected/a.txt".to_string(),
            "protected/del.txt".to_string(),
        ])
    );

    // `protected_phase_end_globs` only includes `at: phase-end`, not review-only lists.
    let at_end: PackManifest = collide_core::yaml::load_yaml(
        br#"
apiVersion: collide/v0
name: end
version: 1.0.0
protectedPaths: { paths: ["protected/**"], at: phase-end }
"#,
        "end.yaml",
    )
    .unwrap();
    let review_only: PackManifest = collide_core::yaml::load_yaml(
        br#"
apiVersion: collide/v0
name: rev
version: 1.0.0
protectedPaths: ["flagged/**"]
"#,
        "rev.yaml",
    )
    .unwrap();
    let packs = BTreeMap::from([("end".into(), at_end), ("rev".into(), review_only)]);
    assert_eq!(protected_phase_end_globs(&packs), vec!["protected/**"]);
}

#[test]
fn changed_config_paths_matches_repo_patterns_only() {
    let config = vec![
        ConfigPath {
            root: ConfigRoot::Repo,
            pattern: ".claude/**".into(),
        },
        ConfigPath {
            root: ConfigRoot::Repo,
            pattern: "CLAUDE.md".into(),
        },
        ConfigPath {
            root: ConfigRoot::Repo,
            pattern: ".mcp.json".into(),
        },
        ConfigPath {
            root: ConfigRoot::Home,
            pattern: ".claude/projects/**".into(),
        },
    ];
    let clean = vec!["src/lib.rs".to_string(), "README.md".to_string()];
    assert!(changed_config_paths(&clean, &config).is_empty());

    let dirty = vec![
        "src/lib.rs".to_string(),
        ".claude/settings.json".to_string(),
        "CLAUDE.md".to_string(),
        "sub/CLAUDE.md".to_string(),
    ];
    assert_eq!(
        changed_config_paths(&dirty, &config),
        vec![".claude/settings.json".to_string(), "CLAUDE.md".to_string()]
    );
}

#[test]
fn matching_point_bindings_matches_phase_points_with_and_without_match() {
    let manifest: PackManifest = collide_core::yaml::load_yaml(
        br#"
apiVersion: collide/v0
name: mine
version: 1.0.0
gates:
  pre: { script: pre.js }
bindings:
  - { point: phase.before_start, match: [make], gate: pre }
  - { point: phase.after_end, script: post.js }
"#,
        "pack.yaml",
    )
    .unwrap();
    let packs = BTreeMap::from([("mine".into(), manifest)]);

    let pre_make = matching_point_bindings(&packs, Point::PhaseBeforeStart, Some("make"));
    assert_eq!(pre_make.len(), 1);
    assert_eq!(pre_make[0].3, "pre");
    assert!(matching_point_bindings(&packs, Point::PhaseBeforeStart, Some("verify")).is_empty());

    let post_any = matching_point_bindings(&packs, Point::PhaseAfterEnd, Some("verify"));
    assert_eq!(post_any.len(), 1);
    assert_eq!(post_any[0].3, "post.js");
}

#[test]
fn review_decide_table_covers_all_seven_rows_and_acceptance_rules() {
    let finding =
        |id: &str, blocking: bool, dest: FindingDestination, rev: Option<&str>| ReviewFinding {
            id: id.into(),
            claim: "claim".into(),
            evidence: "src/lib.rs:1".into(),
            severity: Severity::Medium,
            blocking,
            producer: "src/main.rs:1".into(),
            found_by: vec!["A".into()],
            verdict: FindingVerdict::Accepted,
            destination: dest,
            reverses: rev.map(str::to_string),
            missed_in: None,
        };

    let mut chain = ReviewChainState {
        round: 1,
        budget: 2,
        clean_rounds_required: 1,
        consecutive_clean_rounds: 0,
        closing_fix_done: false,
        closing_fix_changed_behavior: false,
        closing_fix_reviewed: false,
        last_round_findings: vec![],
    };

    // Row 1: reversal wins even with blocking findings.
    chain.record_round(
        1,
        vec![finding(
            "r1-A-1",
            true,
            FindingDestination::Fix,
            Some("r0-A-1"),
        )],
    );
    assert_eq!(
        decide(&chain),
        ReviewAction::Ask(ReviewAskCause::Reversal {
            finding_ids: vec!["r1-A-1".into()]
        })
    );

    // Row 3: blocking under budget -> Fix.
    chain.record_round(
        1,
        vec![finding("r1-A-2", true, FindingDestination::Fix, None)],
    );
    assert_eq!(decide(&chain), ReviewAction::Fix);

    // Row 2: blocking at budget -> Ask(Budget); allow_more_rounds(2) resumes Fix.
    chain.record_round(
        2,
        vec![finding("r2-A-1", true, FindingDestination::Fix, None)],
    );
    assert_eq!(
        decide(&chain),
        ReviewAction::Ask(ReviewAskCause::Budget {
            round: 2,
            budget: 2
        })
    );
    chain.allow_more_rounds(2);
    assert_eq!(decide(&chain), ReviewAction::Fix);

    // Row 4: non-blocking closing-fix (no blocking findings) -> ClosingFix once only.
    chain.record_round(
        3,
        vec![finding(
            "r3-A-1",
            false,
            FindingDestination::ClosingFix,
            None,
        )],
    );
    assert_eq!(decide(&chain), ReviewAction::ClosingFix);

    // Row 5: closing fix that changed product behavior -> one more Review.
    chain.record_closing_fix(true);
    assert_eq!(decide(&chain), ReviewAction::Review);

    // Row 6 & 7: round 4 has MORE non-blocking findings than earlier, zero blocking -> NO count guard, goes to Acceptance!
    chain.record_round(
        4,
        vec![
            finding("r4-A-1", false, FindingDestination::Carry, None),
            finding("r4-A-2", false, FindingDestination::Carry, None),
            finding("r4-B-1", false, FindingDestination::Carry, None),
        ],
    );
    assert_eq!(decide(&chain), ReviewAction::Acceptance);

    // Acceptance checks: empty -> MissingCriteria; unmet -> UnmetAcceptance; all met -> Done.
    assert_eq!(
        evaluate_acceptance(&[]),
        ReviewAction::Ask(ReviewAskCause::MissingCriteria)
    );
    assert_eq!(
        evaluate_acceptance(&[AcceptanceItem {
            id: "c1".into(),
            text: "works".into(),
            status: AcceptanceStatus::Unmet,
            evidence: "failed".into()
        }]),
        ReviewAction::Ask(ReviewAskCause::UnmetAcceptance {
            item_ids: vec!["c1".into()]
        })
    );
    assert_eq!(
        evaluate_acceptance(&[AcceptanceItem {
            id: "c1".into(),
            text: "works".into(),
            status: AcceptanceStatus::Met,
            evidence: "tested".into()
        }]),
        ReviewAction::Done
    );

    // Workflow CEL helper sanity check.
    let vars = BTreeMap::from([("outcome".into(), Value::String("closed".into()))]);
    assert!(eval_workflow_when("outcome == \"closed\"", &vars).unwrap());
    assert!(!eval_workflow_when("outcome == \"done\"", &vars).unwrap());
    assert!(matches!(
        eval_workflow_when("1 + 2", &vars),
        Err(EngineError::Refused { .. })
    ));
}

#[test]
fn diff_scope_cel_routing_distinguishes_docs_tests_and_core_changes() {
    let vars = BTreeMap::new();
    let docs_diff = DiffScope {
        base_commit: "aaa1111".into(),
        head_commit: "bbb2222".into(),
        lines_added: 12,
        lines_removed: 4,
        files: 1,
        paths: vec!["docs/guide.md".into()],
    };
    assert!(docs_diff.is_docs_only());
    assert!(!docs_diff.is_tests_only());
    assert!(
        eval_when_with_diff(
            "diff.docsOnly && diff.linesChanged <= 40",
            &vars,
            &docs_diff
        )
        .unwrap()
    );
    assert!(
        !eval_when_with_diff(
            "diff.linesChanged > 100 || !diff.docsOnly",
            &vars,
            &docs_diff
        )
        .unwrap()
    );

    let tests_diff = DiffScope {
        base_commit: "aaa1111".into(),
        head_commit: "ccc3333".into(),
        lines_added: 25,
        lines_removed: 5,
        files: 2,
        paths: vec![
            "app/test/runs-ui.test.tsx".into(),
            "core/tests/foo.rs".into(),
        ],
    };
    assert!(tests_diff.is_tests_only());
    assert!(eval_when_with_diff("diff.testsOnly && diff.files <= 3", &vars, &tests_diff).unwrap());

    let core_diff = DiffScope {
        base_commit: "aaa1111".into(),
        head_commit: "ddd4444".into(),
        lines_added: 180,
        lines_removed: 40,
        files: 4,
        paths: vec!["core/src/engine.rs".into(), "host/src/daemon.rs".into()],
    };
    assert!(!core_diff.is_docs_only());
    assert!(!core_diff.is_tests_only());
    assert!(
        eval_when_with_diff(
            "!diff.docsOnly && !diff.testsOnly && diff.linesChanged > 100",
            &vars,
            &core_diff
        )
        .unwrap()
    );
}

#[test]
fn deterministic_review_brief_includes_diff_checks_dismissed_findings_and_rulings() {
    let input = ReviewBriefInput {
        task_id: "ts-0323-pj".into(),
        task_title: "Deterministic review briefs".into(),
        task_body: "## Success criteria\n- Fast fail works.".into(),
        round: 2,
        diff: DiffScope {
            base_commit: "1111111".into(),
            head_commit: "2222222".into(),
            lines_added: 42,
            lines_removed: 8,
            files: 2,
            paths: vec![
                "core/src/review_loop.rs".into(),
                "core/src/engine.rs".into(),
            ],
        },
        checks: vec![CheckSummary {
            name: "collide-checks".into(),
            command: "pnpm check".into(),
            passed: true,
            duration_ms: 410,
            output_excerpt: "names: ok, deps: ok".into(),
        }],
        dismissed_findings: vec![ReviewFinding {
            id: "f-1".into(),
            claim: "Unnecessary clone".into(),
            evidence: "Owned value required by API".into(),
            severity: Severity::Low,
            blocking: false,
            producer: "reviewer-a".into(),
            found_by: vec!["reviewer-a".into()],
            verdict: FindingVerdict::Dismissed,
            destination: FindingDestination::Dismissed,
            reverses: None,
            missed_in: None,
        }],
        owner_rulings: vec!["Keep core sans-IO".into()],
    };

    let brief_a = build_review_brief(&input);
    let brief_b = build_review_brief(&input);
    assert_eq!(
        brief_a, brief_b,
        "brief generation must be 100% deterministic"
    );
    assert!(brief_a.contains("# Review Brief — Round 2"));
    assert!(brief_a.contains("`1111111..2222222`"));
    assert!(brief_a.contains("2 file(s), +42 / -8 (50 lines changed)"));
    assert!(brief_a.contains("[PASS]"));
    assert!(brief_a.contains("Prior Dismissed Findings"));
    assert!(brief_a.contains("`f-1`"));
    assert!(brief_a.contains("Keep core sans-IO"));
}

#[test]
fn fast_fail_checks_skip_reviewer_fanout_and_route_directly_to_fix() {
    let failing = vec![
        CheckSummary {
            name: "typecheck".into(),
            command: "pnpm typecheck".into(),
            passed: true,
            duration_ms: 600,
            output_excerpt: String::new(),
        },
        CheckSummary {
            name: "unit".into(),
            command: "cargo test -p collide-core".into(),
            passed: false,
            duration_ms: 900,
            output_excerpt: "assertion failed".into(),
        },
    ];
    assert_eq!(fast_fail_before_review(&failing), Some(ReviewAction::Fix));

    let passing = vec![CheckSummary {
        name: "typecheck".into(),
        command: "pnpm typecheck".into(),
        passed: true,
        duration_ms: 600,
        output_excerpt: String::new(),
    }];
    assert_eq!(fast_fail_before_review(&passing), None);
}

struct ReadOnlyFakeAdapter(FakeAdapter);

impl AgentAdapter for ReadOnlyFakeAdapter {
    fn capabilities(&self) -> collide_core::agent::Capabilities {
        self.0.capabilities()
    }

    fn launch(
        &self,
        request: &collide_core::adapter::LaunchRequest,
    ) -> Result<collide_core::adapter::LaunchSpec, collide_core::adapter::LaunchError> {
        if !request.role.read_only {
            return Err(collide_core::adapter::LaunchError::Invalid {
                message: "read-only adapter refuses mutating roles".into(),
            });
        }
        self.0.launch(request)
    }

    fn session(
        &self,
        request: &collide_core::adapter::LaunchRequest,
    ) -> Box<dyn collide_core::adapter::AgentSession + Send> {
        self.0.session(request)
    }

    fn config_paths(&self) -> Vec<collide_core::adapter::ConfigPath> {
        self.0.config_paths()
    }

    fn interactive_command(
        &self,
        session: &collide_core::adapter::SessionRef,
    ) -> Option<collide_core::adapter::CommandSpec> {
        self.0.interactive_command(session)
    }

    fn supports_mutating_roles(&self) -> bool {
        false
    }
}

#[test]
fn mixed_model_review_fanout_records_attribution_and_refuses_mutating_readonly_adapter() {
    let workflow: Workflow = serde_json::from_value(json!({
        "phases": {
            "build": { "role": "collide/builder", "prompt": "build", "then": "review-a" },
            "review-a": { "role": "collide/reviewer-a", "prompt": "review", "then": "review-b" },
            "review-b": { "role": "collide/reviewer-b", "prompt": "review", "then": { "end": "done" } }
        }
    }))
    .unwrap();
    let mut manifest: PackManifest = serde_json::from_value(json!({
        "apiVersion": "collide/v0",
        "name": "collide",
        "roles": {
            "builder": {
                "agent": "claude",
                "model": "claude-sonnet-4-6",
                "readOnly": false
            },
            "reviewer-a": {
                "agent": "claude",
                "model": "claude-sonnet-4-6",
                "readOnly": true
            },
            "reviewer-b": {
                "agent": "codex",
                "model": "o3",
                "readOnly": true
            }
        }
    }))
    .unwrap();
    manifest.integrations.insert(
        "merge-local".to_string(),
        HookEntry {
            script: "hooks/merge-local.ts".to_string(),
            timeout: None,
            grace: None,
            outputs: BTreeMap::new(),
        },
    );
    let mut packs = BTreeMap::from([("collide".into(), manifest)]);

    let claude = FakeAdapter::new(Vec::new());
    let codex = ReadOnlyFakeAdapter(FakeAdapter::new(Vec::new()));
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let engine = Engine {
        adapters: BTreeMap::from([
            ("claude".into(), &claude as &dyn AgentAdapter),
            ("codex".into(), &codex as &dyn AgentAdapter),
        ]),
        hooks: &hooks,
        provider: &provider,
    };

    let req = RunRequest {
        tasks: vec![sample_cached_task("ts-0330-hq")],
        workflow: "collide/review".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };

    let preview = engine
        .preview(&req, &workflow, &packs)
        .expect("mixed-model readOnly reviewer fan-out must pass preview");
    assert_eq!(
        preview.models["collide/reviewer-a"].name,
        "claude-sonnet-4-6"
    );
    assert_eq!(preview.models["collide/reviewer-b"].name, "o3");

    // Verify fan-out join across mixed-model reviewer instances.
    let phase = PhaseRun {
        run: "r-cross".into(),
        name: "review".into(),
        kind: PhaseKind::Fanout,
        round: 1,
        role: Some("reviewer".into()),
        instances: vec![
            PhaseInstance {
                id: "A".into(),
                model: Some("claude-sonnet-4-6".into()),
                session_id: Some("sess-a".into()),
                state: PhaseState::Ended {},
            },
            PhaseInstance {
                id: "B".into(),
                model: Some("o3".into()),
                session_id: Some("sess-b".into()),
                state: PhaseState::Ended {},
            },
        ],
        start_head: None,
        end_head: None,
        dir: "/tmp/p-cross".into(),
        sandboxes: vec![],
        outputs: vec![],
        final_reports: vec![],
        gate_results: BTreeMap::new(),
        labels: vec![],
        ask_human: vec![],
    };
    assert_eq!(
        engine.join_fanout(&phase).unwrap(),
        FanoutJoin::Joined {
            ended: vec!["A".into(), "B".into()],
            failed: vec![],
        }
    );

    let round = ReviewRoundRecord::from_fanout(
        1,
        vec![
            ReviewerParticipant {
                reviewer_id: "A".into(),
                agent: "claude".into(),
                model: "claude-sonnet-4-6".into(),
            },
            ReviewerParticipant {
                reviewer_id: "B".into(),
                agent: "codex".into(),
                model: "o3".into(),
            },
        ],
        vec![ReviewFinding {
            id: "f-cross-1".into(),
            claim: "Missing bounds check".into(),
            evidence: "core/src/engine.rs:280".into(),
            severity: Severity::High,
            blocking: true,
            producer: "B".into(),
            found_by: vec!["B".into(), "A".into(), "B".into()],
            verdict: FindingVerdict::Accepted,
            destination: FindingDestination::Fix,
            reverses: None,
            missed_in: None,
        }],
    );
    assert_eq!(round.reviewers.len(), 2);
    assert_eq!(
        round.findings[0].found_by,
        vec![
            "B:codex/o3".to_string(),
            "A:claude/claude-sonnet-4-6".to_string()
        ]
    );

    // Now assign the read-only `codex` adapter to the mutating `builder` role -> MUST be refused at preview!
    packs
        .get_mut("collide")
        .unwrap()
        .roles
        .get_mut("builder")
        .unwrap()
        .agent = "codex".into();

    let err = engine
        .preview(&req, &workflow, &packs)
        .expect_err("assigning read-only adapter to mutating builder role must be refused");
    assert!(
        err.iter()
            .any(|e| e.to_string().contains("mutating") && e.to_string().contains("codex")),
        "expected mutating role refusal mentioning `codex`, got: {err:?}"
    );
}

/// A provider whose `apply` fails, and whose `get` fails too when `blind`.
struct Broken {
    inner: FakeProvider,
    blind: bool,
}

fn down() -> ProviderError {
    ProviderError::Failed {
        message: "down".into(),
    }
}

impl TaskProvider for Broken {
    fn initialize(&self, params: &InitializeParams) -> Result<InitializeResult, ProviderError> {
        self.inner.initialize(params)
    }
    fn list(&self, params: &ListParams) -> Result<ListResult, ProviderError> {
        self.inner.list(params)
    }
    fn get(&self, params: &GetParams) -> Result<GetResult, ProviderError> {
        if self.blind {
            return Err(down());
        }
        self.inner.get(params)
    }
    fn watch(&self, params: &WatchParams) -> Result<WatchResult, ProviderError> {
        self.inner.watch(params)
    }
    fn apply(&self, _params: &ApplyParams) -> Result<ApplyResult, ProviderError> {
        Err(down())
    }
    fn preview(&self, params: &ApplyParams) -> Result<PreviewResult, ProviderError> {
        self.inner.preview(params)
    }
}

#[test]
fn start_run_returns_a_failed_and_an_unknown_on_start_result() {
    let packs = load_collide_pack();
    let mut quick = packs["collide"].workflows["quick"].clone();
    // A second op, to show what an unknown outcome leaves unrun.
    quick.on_start.push(quick.on_start[0].clone());
    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0001")],
        workflow: "collide/quick".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    for blind in [false, true] {
        let provider = Broken {
            inner: FakeProvider::new().with_task(fake_task(
                "fake-0001",
                "Task",
                "todo",
                Category::Backlog,
            )),
            blind,
        };
        let hooks = FakeHookRunner::new();
        let adapter = FakeAdapter::new(Vec::new());
        let engine = Engine {
            adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
            hooks: &hooks,
            provider: &provider,
        };
        let preview = engine.preview(&req, &quick, &packs).unwrap();
        let (_, results) = engine
            .start_run(
                &req,
                &quick,
                &preview,
                &MemoryLog::default(),
                &default_initialize(),
            )
            .unwrap();
        assert_eq!(results.len(), 2);
        if blind {
            assert!(matches!(
                results[0].result,
                Some(StepRun::OutcomeUnknown(_))
            ));
            assert_eq!(results[1].result, None);
        } else {
            assert!(matches!(results[0].result, Some(StepRun::Failed { .. })));
            assert!(matches!(results[1].result, Some(StepRun::Failed { .. })));
        }
    }
}

#[test]
fn on_start_and_on_end_fire_task_before_status_and_when_reads_outcome() {
    use collide_core::change::Via;
    use collide_core::events::EventBody;
    use collide_core::hook::{HookKind, HookStatus};
    use collide_core::points::Point;
    use collide_core::steps::StepLog;
    use collide_core::testing::hook_result;

    let pack: PackManifest = serde_json::from_value(json!({
        "apiVersion": "collide/v0",
        "name": "hooked",
        "gates": {
            "guard-active": { "script": "hooks/active.sh" },
            "guard-review": { "script": "hooks/review.sh" }
        },
        "bindings": [
            { "point": "task.before_status", "match": ["active"], "gate": "guard-active" },
            { "point": "task.before_status", "match": ["review"], "gate": "guard-review" }
        ],
        "roles": {
            "builder": { "agent": "claude" }
        },
        "workflows": {
            "ship": {
                "on_start": [{ "op": "setStatus", "args": { "category": "active" } }],
                "on_end": [{ "op": "setStatus", "args": { "category": "review" }, "when": "outcome == \"closed\"" }],
                "phases": {
                    "build": { "role": "builder", "prompt": "build", "then": { "end": "closed" } }
                }
            }
        }
    }))
    .unwrap();
    let wf = pack.workflows["ship"].clone();
    let packs = BTreeMap::from([("hooked".into(), pack)]);
    let provider = FakeProvider::new().with_task(fake_task(
        "fake-0001",
        "Ship it",
        "todo",
        Category::Ready,
    ));
    let hooks = FakeHookRunner::new()
        .on("hooked/guard-active", [Ok(hook_result(HookStatus::Ok, "ok"))])
        .on("hooked/guard-review", [Ok(hook_result(HookStatus::Ok, "ok"))]);
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };
    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0001")],
        workflow: "hooked/ship".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    let init = default_initialize();
    let preview = engine.preview(&req, &wf, &packs).unwrap();
    let run = engine.adopt(
        &RunRequest {
            adoption: Some(Adoption {
                phase: "build".into(),
                round: 1,
            }),
            ..req
        },
        &wf,
        &preview,
    )
    .unwrap();

    let log = MemoryLog::default();
    let start_res = engine
        .run_workflow_ops_with_packs("on_start", &wf.on_start, &run, None, &log, &init, &packs)
        .unwrap();
    assert!(matches!(start_res[0].result, Some(StepRun::Succeeded { .. })));
    assert_eq!(provider.applied().len(), 1);
    assert_eq!(provider.applied()[0].args.get("category"), Some(&json!("active")));
    assert_eq!(
        provider
            .get(&GetParams {
                id: "fake-0001".into(),
                checkout: None
            })
            .unwrap()
            .task
            .unwrap()
            .state
            .status,
        "doing"
    );

    // `outcome == "aborted"` skips `on_end` and does not fire `task.before_status`.
    let skipped = engine
        .run_workflow_ops_with_packs(
            "on_end",
            &wf.on_end,
            &run,
            Some("aborted"),
            &log,
            &init,
            &packs,
        )
        .unwrap();
    assert!(skipped.is_empty());
    assert_eq!(hooks.calls().len(), 1);
    assert_eq!(provider.applied().len(), 1);

    // `outcome == "closed"` fires `guard-review` (not `guard-active`) and moves to `review`.
    let end_res = engine
        .run_workflow_ops_with_packs(
            "on_end",
            &wf.on_end,
            &run,
            Some("closed"),
            &log,
            &init,
            &packs,
        )
        .unwrap();
    assert!(matches!(end_res[0].result, Some(StepRun::Succeeded { .. })));
    assert_eq!(provider.applied().len(), 2);
    assert_eq!(
        provider
            .get(&GetParams {
                id: "fake-0001".into(),
                checkout: None
            })
            .unwrap()
            .task
            .unwrap()
            .state
            .status,
        "review"
    );

    let calls = hooks.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].kind, HookKind::Point);
    assert_eq!(calls[0].input.hook, "hooked/guard-active");
    let c0 = calls[0].input.change.as_ref().unwrap();
    assert_eq!(c0.via, Via::Workflow);
    assert_eq!(c0.from.as_ref().unwrap().status, "todo");
    assert_eq!(c0.to.as_ref().unwrap().status, "doing");
    assert!(c0.category_moved);

    assert_eq!(calls[1].input.hook, "hooked/guard-review");
    let c1 = calls[1].input.change.as_ref().unwrap();
    assert_eq!(c1.from.as_ref().unwrap().status, "doing");
    assert_eq!(c1.to.as_ref().unwrap().status, "review");

    let verdicts: Vec<_> = log
        .events()
        .unwrap()
        .into_iter()
        .filter_map(|e| match e.body {
            EventBody::GateVerdict {
                gate, point, status, ..
            } => Some((gate, point, status)),
            _ => None,
        })
        .collect();
    assert_eq!(
        verdicts,
        vec![
            ("guard-active".into(), Some(Point::TaskBeforeStatus), HookStatus::Ok),
            ("guard-review".into(), Some(Point::TaskBeforeStatus), HookStatus::Ok),
        ]
    );

    // Refusing `task.before_status` stops `apply` from running.
    let blocker = FakeHookRunner::new()
        .on("hooked/guard-active", [Ok(hook_result(HookStatus::Refused, "blocked by policy"))]);
    let provider2 = FakeProvider::new().with_task(fake_task(
        "fake-0002",
        "Blocked",
        "todo",
        Category::Ready,
    ));
    let engine2 = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &blocker,
        provider: &provider2,
    };
    let mut run2 = run.clone();
    run2.tasks[0].key = "fake:fake-0002".into();
    let blocked = engine2
        .run_workflow_ops_with_packs(
            "on_start",
            &wf.on_start,
            &run2,
            None,
            &MemoryLog::default(),
            &init,
            &packs,
        )
        .unwrap();
    assert!(matches!(
        &blocked[0].result,
        Some(StepRun::Failed { message }) if message.contains("blocked by policy")
    ));
    assert!(provider2.applied().is_empty());
}

#[test]
fn preview_refuses_missing_operations_and_categories_on_smaller_provider() {
    use collide_core::item::{OpDecl, StatusDecl};
    use collide_core::provider::{Capabilities, Scope};

    let mut init = default_initialize();
    init.scope = Scope::Global;
    init.statuses = vec![
        StatusDecl {
            name: "todo".into(),
            category: Category::Ready,
            unmapped: false,
        },
        StatusDecl {
            name: "doing".into(),
            category: Category::Active,
            unmapped: false,
        },
    ];
    init.category_status = BTreeMap::from([
        (Category::Ready, "todo".into()),
        (Category::Active, "doing".into()),
    ]);
    init.ops = vec![OpDecl {
        name: "create".into(),
        moves_to: None,
        args: None,
        checkouts: Vec::new(),
    }];
    init.capabilities = Capabilities {
        watch: false,
        create: true,
        collections: false,
        preview: false,
    };

    let provider = FakeProvider::new()
        .with_initialize(init.clone())
        .with_task(fake_task("fake-0001", "Minimal", "todo", Category::Ready));
    let packs = load_collide_pack();
    let quick = packs["collide"].workflows["quick"].clone();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };
    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0001")],
        workflow: "collide/quick".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    let errs = engine.preview(&req, &quick, &packs).unwrap_err();
    let joined: String = errs
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("operation `setStatus`"), "{joined}");

    // Now declare `setStatus` but omit `review` category status.
    init.ops = vec![OpDecl {
        name: "setStatus".into(),
        moves_to: None,
        args: Some(json!({
            "type": "object",
            "properties": {
                "category": { "enum": ["ready", "active"] }
            }
        })),
        checkouts: Vec::new(),
    }];
    let provider2 = FakeProvider::new()
        .with_initialize(init)
        .with_task(fake_task("fake-0001", "No review", "todo", Category::Ready));
    let engine2 = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider2,
    };
    let errs2 = engine2.preview(&req, &quick, &packs).unwrap_err();
    let joined2: String = errs2
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined2.contains("category `review`"), "{joined2}");
}

#[test]
fn preview_refuses_workflow_using_task_fields_for_several_tasks() {
    let pack: PackManifest = serde_json::from_value(json!({
        "apiVersion": "collide/v0",
        "name": "demo",
        "roles": {
            "builder": {
                "agent": "claude",
                "env": { "LABEL": "{{ task.labelId }}" }
            }
        },
        "workflows": {
            "labeled": {
                "phases": {
                    "build": { "role": "builder", "prompt": "build" }
                }
            }
        }
    }))
    .unwrap();
    let wf = pack.workflows["labeled"].clone();
    let packs = BTreeMap::from([("demo".into(), pack)]);
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };

    // Single task is accepted.
    let single = RunRequest {
        tasks: vec![sample_cached_task("fake-0001")],
        workflow: "demo/labeled".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    assert!(engine.preview(&single, &wf, &packs).is_ok());

    // Multiple tasks are refused, naming `task.labelId`.
    let many = RunRequest {
        tasks: vec![
            sample_cached_task("fake-0001"),
            sample_cached_task("fake-0002"),
        ],
        workflow: "demo/labeled".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    let errs = engine.preview(&many, &wf, &packs).unwrap_err();
    let joined: String = errs
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("task.labelId"), "{joined}");
}

#[test]
fn lifecycle_when_with_missing_outcome_binds_null_without_substring_skip() {
    let pack: PackManifest = serde_json::from_value(json!({
        "apiVersion": "collide/v0",
        "name": "when_null",
        "launch": {
            "outcome_mode": { "type": "string", "default": "slow" }
        },
        "roles": {
            "builder": { "agent": "claude" }
        },
        "workflows": {
            "check": {
                "params": ["outcome_mode"],
                "on_start": [
                    { "op": "setStatus", "args": { "category": "active" }, "when": "outcome == \"closed\"" },
                    { "op": "setStatus", "args": { "category": "review" }, "when": "launch.outcome_mode == \"fast\"" },
                    { "op": "setStatus", "args": { "category": "done" }, "when": "outcome != \"closed\"" }
                ],
                "phases": {
                    "build": { "role": "builder", "prompt": "build", "then": { "end": "closed" } }
                }
            }
        }
    }))
    .unwrap();
    let wf = pack.workflows["check"].clone();
    let packs = BTreeMap::from([("when_null".into(), pack)]);
    let provider = FakeProvider::new().with_task(fake_task(
        "fake-0001",
        "Null outcome",
        "todo",
        Category::Ready,
    ));
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider,
    };
    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0001")],
        workflow: "when_null/check".into(),
        line: "main".into(),
        launch: BTreeMap::from([("outcome_mode".into(), json!("fast"))]),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };
    let init = default_initialize();
    let preview = engine.preview(&req, &wf, &packs).unwrap();
    let run = engine
        .adopt(
            &RunRequest {
                adoption: Some(Adoption {
                    phase: "build".into(),
                    round: 1,
                }),
                ..req
            },
            &wf,
            &preview,
        )
        .unwrap();

    let res = engine
        .run_workflow_ops_with_packs("on_start", &wf.on_start, &run, None, &MemoryLog::default(), &init, &packs)
        .unwrap();
    let applied_categories: Vec<_> = provider
        .applied()
        .iter()
        .filter_map(|p| p.args.get("category").and_then(|v| v.as_str()).map(str::to_string))
        .collect();
    // `outcome == "closed"` skipped without error; `launch.outcome_mode == "fast"` and `outcome != "closed"` both ran.
    assert_eq!(res.len(), 2);
    assert_eq!(applied_categories, vec!["review", "done"]);
}

#[test]
fn preview_checks_kind_custom_statuses_and_category_enum() {
    use collide_core::item::{KindDecl, OpDecl, StatusDecl};

    let packs = load_collide_pack();
    let quick = packs["collide"].workflows["quick"].clone();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let req = RunRequest {
        tasks: vec![sample_cached_task("fake-0001")],
        workflow: "collide/quick".into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment: None,
        start_override: None,
    };

    // (a) Provider declares `review` globally and in the enum, but the task's kind has custom statuses omitting `review`.
    let mut init_kind = default_initialize();
    init_kind.kinds.push(KindDecl {
        name: "note".into(),
        statuses: vec![
            StatusDecl {
                name: "open".into(),
                category: Category::Ready,
                unmapped: false,
            },
            StatusDecl {
                name: "working".into(),
                category: Category::Active,
                unmapped: false,
            },
        ],
        ops: Vec::new(),
        transitions: Vec::new(),
        roles: Vec::new(),
    });
    let mut note_task = fake_task("fake-0001", "Note", "open", Category::Ready);
    note_task.kind = Some("note".into());
    let provider_kind = FakeProvider::new()
        .with_initialize(init_kind)
        .with_task(note_task);
    let engine_kind = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider_kind,
    };
    let mut cached_note = sample_cached_task("fake-0001");
    cached_note.task.kind = Some("note".into());
    let req_note = RunRequest {
        tasks: vec![cached_note],
        ..req.clone()
    };
    let errs_kind = engine_kind.preview(&req_note, &quick, &packs).unwrap_err();
    let joined_kind: String = errs_kind
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined_kind.contains("category `review`"), "{joined_kind}");

    // (b) Provider declares `review` in global statuses and `category_status`, but `properties.category.enum` omits `review`.
    let mut init_enum = default_initialize();
    init_enum.ops = vec![OpDecl {
        name: "setStatus".into(),
        moves_to: None,
        args: Some(json!({
            "type": "object",
            "properties": {
                "category": { "enum": ["ready", "active"] }
            }
        })),
        checkouts: Vec::new(),
    }];
    let provider_enum = FakeProvider::new()
        .with_initialize(init_enum)
        .with_task(fake_task("fake-0001", "Enum", "todo", Category::Ready));
    let engine_enum = Engine {
        adapters: BTreeMap::from([("claude".into(), &adapter as &dyn AgentAdapter)]),
        hooks: &hooks,
        provider: &provider_enum,
    };
    let errs_enum = engine_enum.preview(&req, &quick, &packs).unwrap_err();
    let joined_enum: String = errs_enum
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined_enum.contains("category `review`"), "{joined_enum}");
    assert!(
        joined_enum.contains("operation `setStatus`"),
        "{joined_enum}"
    );
}
