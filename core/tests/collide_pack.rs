//! Contract tests for the built-in `packs/collide/` pack (`ts-0362-mp`):
//! 1. Pack manifest check + unresolved name check (every role, prompt, definition, integration, script, and artifact
//!    reference resolves both in the manifest and on disk).
//! 2. `readOnly` enforcement and declared `required_sections` for the reviewer phase.
//! 3. Table test holding `packs/collide/src/workflow/next.ts` to every row of `core/src/review_loop.rs::decide()`
//!    and every case of `core/src/review_loop.rs::evaluate_acceptance()`.
//! 4. Prompt snapshots and `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` wording invariants.

use collide_core::pack::PackManifest;
use collide_core::pack_check::check_manifest;
use collide_core::review_loop::{
    AcceptanceItem, AcceptanceStatus, FindingDestination, FindingVerdict, ReviewAction,
    ReviewAskCause, ReviewChainState, ReviewFinding, Severity, decide, evaluate_acceptance,
};
use collide_core::workflow::{Phase, Prompt, Then};
use collide_core::yaml::load_yaml_file;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

fn repo_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(rel)
}

fn pack_dir() -> PathBuf {
    repo_path("packs/collide")
}

fn load_manifest() -> PackManifest {
    load_yaml_file(&pack_dir().join("pack.yaml")).expect("packs/collide/pack.yaml must load")
}

fn expected_token(action: &ReviewAction) -> &'static str {
    match action {
        ReviewAction::Fix => "fix",
        ReviewAction::ClosingFix => "closing_fix",
        ReviewAction::Review => "review",
        ReviewAction::Acceptance => "acceptance",
        ReviewAction::Done => "close",
        ReviewAction::Ask(ReviewAskCause::Reversal { .. }) => "ask_reversal",
        ReviewAction::Ask(ReviewAskCause::Budget { .. }) => "ask_budget",
        ReviewAction::Ask(ReviewAskCause::UnmetAcceptance { .. }) => "ask_acceptance",
        ReviewAction::Ask(ReviewAskCause::MissingCriteria) => "ask_missing_criteria",
    }
}

fn run_next_script(payload: &Value) -> Value {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let result_path = std::env::temp_dir().join(format!(
        "collide-next-ts-test-{}-{n}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&result_path);

    let script = pack_dir().join("src/workflow/next.ts");
    let mut child = Command::new("node")
        .arg(&script)
        .env("COLLIDE_RESULT", &result_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node must run packs/collide/src/workflow/next.ts");

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(serde_json::to_string(payload).unwrap().as_bytes())
        .unwrap();

    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "next.ts failed ({}): stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let raw = std::fs::read_to_string(&result_path).expect("next.ts must write COLLIDE_RESULT");
    let _ = std::fs::remove_file(&result_path);
    serde_json::from_str(&raw).expect("COLLIDE_RESULT must be valid JSON")
}

fn make_finding(
    id: &str,
    verdict: FindingVerdict,
    blocking: bool,
    destination: FindingDestination,
    reverses: Option<&str>,
) -> ReviewFinding {
    ReviewFinding {
        id: id.into(),
        claim: "test claim".into(),
        evidence: "core/src/review_loop.rs:1".into(),
        severity: Severity::Medium,
        blocking,
        producer: "core/src/engine.rs:1".into(),
        found_by: vec!["A".into()],
        verdict,
        destination,
        reverses: reverses.map(str::to_string),
        missed_in: None,
    }
}

fn state_json(state: &ReviewChainState) -> Value {
    json!({
        "round": state.round,
        "budget": state.budget,
        "clean_rounds_required": state.clean_rounds_required,
        "consecutive_clean_rounds": state.consecutive_clean_rounds,
        "closing_fix_done": state.closing_fix_done,
        "closing_fix_changed_behavior": state.closing_fix_changed_behavior,
        "closing_fix_reviewed": state.closing_fix_reviewed,
        "last_round_findings": state.last_round_findings,
    })
}

#[test]
fn collide_pack_loads_with_no_unresolved_names_and_declares_revision_35_review() {
    let manifest = load_manifest();
    assert_eq!(check_manifest(&manifest), Ok(()));

    let dir = pack_dir();
    let review = manifest
        .workflows
        .get("review")
        .expect("collide/review must be declared");
    let phases: Vec<&str> = review.phases.iter().map(|(name, _)| name).collect();
    assert_eq!(
        phases,
        [
            "build",
            "review",
            "adjudicate",
            "fix",
            "closing_fix",
            "acceptance"
        ]
    );

    // Every role definition file exists on disk.
    for (role_name, role) in &manifest.roles {
        let def = role
            .definition
            .as_deref()
            .unwrap_or_else(|| panic!("role `{role_name}` must declare definition"));
        assert!(
            dir.join(def).is_file(),
            "role `{role_name}` definition missing: {def}"
        );
    }

    // Reviewer, adjudicator, and acceptance roles are strictly read-only.
    for role_name in ["reviewer", "adjudicator", "acceptance"] {
        assert!(
            manifest
                .roles
                .get(role_name)
                .expect("role must exist")
                .read_only,
            "role `{role_name}` must be readOnly: true"
        );
    }

    // Every prompt file exists on disk.
    for (prompt_name, rel) in &manifest.prompts {
        assert!(
            dir.join(rel).is_file(),
            "prompt `{prompt_name}` missing: {rel}"
        );
    }

    // Every integration script exists on disk.
    for (int_name, hook) in &manifest.integrations {
        assert!(
            dir.join(&hook.script).is_file(),
            "integration `{int_name}` script missing: {}",
            hook.script
        );
    }

    // Every workflow reference (integrate, role, prompt, decision script, show artifacts) resolves cleanly.
    let mut produced: BTreeSet<String> = BTreeSet::new();
    for (wf_name, wf) in &manifest.workflows {
        if let Some(int_ref) = &wf.integrate {
            let local = int_ref
                .strip_prefix("collide/")
                .unwrap_or_else(|| panic!("workflow `{wf_name}` integrate `{int_ref}`"));
            assert!(
                manifest.integrations.contains_key(local),
                "workflow `{wf_name}` references unknown integration `{int_ref}`"
            );
        }
        for (phase_name, phase) in wf.phases.iter() {
            if let Phase::Agent(agent) = phase {
                assert!(
                    manifest.roles.contains_key(&agent.role),
                    "workflow `{wf_name}` phase `{phase_name}` references unknown role `{}`",
                    agent.role
                );
                match &agent.prompt {
                    Prompt::Name(name) => assert!(
                        manifest.prompts.contains_key(name),
                        "workflow `{wf_name}` phase `{phase_name}` references unknown prompt `{name}`"
                    ),
                    Prompt::Artifact(art) => assert!(
                        produced.contains(&art.artifact),
                        "workflow `{wf_name}` phase `{phase_name}` references unknown artifact `{}`",
                        art.artifact
                    ),
                }
                for out in &agent.outputs {
                    produced.insert(format!("{phase_name}/{out}"));
                }
            }
            if let Some(Then::Decision(decision)) = phase.then() {
                assert!(
                    dir.join(&decision.script).is_file(),
                    "workflow `{wf_name}` phase `{phase_name}` script missing: {}",
                    decision.script
                );
                for shown in &decision.show {
                    assert!(
                        produced.contains(shown),
                        "workflow `{wf_name}` phase `{phase_name}` show artifact `{shown}` not produced by any phase"
                    );
                }
            }
        }
    }

    // Review phase declares its required report sections.
    let Some(Phase::Agent(review_phase)) = review.phases.get("review") else {
        panic!("review phase must be an agent phase");
    };
    assert_eq!(
        review_phase.required_sections,
        ["verdict", "findings", "acceptance", "checks run"]
    );
    assert_eq!(review_phase.outputs, ["findings.md"]);
}

#[test]
fn decision_script_matches_every_row_of_review_loop_decide_and_acceptance() {
    let cases: Vec<(&str, ReviewChainState)> = vec![
        (
            "row 1: accepted reversal beats blocking findings",
            ReviewChainState {
                round: 1,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 0,
                closing_fix_done: false,
                closing_fix_changed_behavior: false,
                closing_fix_reviewed: false,
                last_round_findings: vec![make_finding(
                    "r1-A-1",
                    FindingVerdict::Accepted,
                    true,
                    FindingDestination::Fix,
                    Some("r0-A-1"),
                )],
            },
        ),
        (
            "row 1 ignored for dismissed reversal",
            ReviewChainState {
                round: 1,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 1,
                closing_fix_done: false,
                closing_fix_changed_behavior: false,
                closing_fix_reviewed: false,
                last_round_findings: vec![make_finding(
                    "r1-A-1",
                    FindingVerdict::Dismissed,
                    true,
                    FindingDestination::Dismissed,
                    Some("r0-A-1"),
                )],
            },
        ),
        (
            "row 2: accepted blocking finding at budget asks owner",
            ReviewChainState {
                round: 5,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 0,
                closing_fix_done: false,
                closing_fix_changed_behavior: false,
                closing_fix_reviewed: false,
                last_round_findings: vec![make_finding(
                    "r5-A-1",
                    FindingVerdict::Accepted,
                    true,
                    FindingDestination::Fix,
                    None,
                )],
            },
        ),
        (
            "row 3: accepted blocking finding under budget routes to fix",
            ReviewChainState {
                round: 2,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 0,
                closing_fix_done: false,
                closing_fix_changed_behavior: false,
                closing_fix_reviewed: false,
                last_round_findings: vec![make_finding(
                    "r2-A-1",
                    FindingVerdict::Accepted,
                    true,
                    FindingDestination::Fix,
                    None,
                )],
            },
        ),
        (
            "row 4: closing-fix finding when no closing fix done yet",
            ReviewChainState {
                round: 2,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 1,
                closing_fix_done: false,
                closing_fix_changed_behavior: false,
                closing_fix_reviewed: false,
                last_round_findings: vec![make_finding(
                    "r2-A-2",
                    FindingVerdict::Accepted,
                    false,
                    FindingDestination::ClosingFix,
                    None,
                )],
            },
        ),
        (
            "row 4 skipped once closing fix is already done",
            ReviewChainState {
                round: 3,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 1,
                closing_fix_done: true,
                closing_fix_changed_behavior: false,
                closing_fix_reviewed: false,
                last_round_findings: vec![make_finding(
                    "r3-A-1",
                    FindingVerdict::Accepted,
                    false,
                    FindingDestination::ClosingFix,
                    None,
                )],
            },
        ),
        (
            "row 5: closing fix changed product behavior and awaits review",
            ReviewChainState {
                round: 2,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 1,
                closing_fix_done: true,
                closing_fix_changed_behavior: true,
                closing_fix_reviewed: false,
                last_round_findings: vec![],
            },
        ),
        (
            "row 6: consecutive clean rounds below required loops to review",
            ReviewChainState {
                round: 1,
                budget: 5,
                clean_rounds_required: 2,
                consecutive_clean_rounds: 1,
                closing_fix_done: false,
                closing_fix_changed_behavior: false,
                closing_fix_reviewed: false,
                last_round_findings: vec![],
            },
        ),
        (
            "row 7: many non-blocking carry findings still advance to acceptance",
            ReviewChainState {
                round: 3,
                budget: 5,
                clean_rounds_required: 1,
                consecutive_clean_rounds: 1,
                closing_fix_done: true,
                closing_fix_changed_behavior: true,
                closing_fix_reviewed: true,
                last_round_findings: vec![
                    make_finding(
                        "r3-A-1",
                        FindingVerdict::Accepted,
                        false,
                        FindingDestination::Carry,
                        None,
                    ),
                    make_finding(
                        "r3-A-2",
                        FindingVerdict::Accepted,
                        false,
                        FindingDestination::Carry,
                        None,
                    ),
                    make_finding(
                        "r3-B-1",
                        FindingVerdict::Accepted,
                        false,
                        FindingDestination::Carry,
                        None,
                    ),
                ],
            },
        ),
    ];

    for (label, state) in cases {
        let rust_action = decide(&state);
        let want = expected_token(&rust_action);
        let result = run_next_script(&json!({ "mode": "decide", "state": state_json(&state) }));
        assert_eq!(result["status"], "ok", "{label}: {result}");
        assert_eq!(
            result["outputs"]["token"].as_str(),
            Some(want),
            "{label}: rust={rust_action:?}, js={result}"
        );
    }

    // Acceptance cases mirror `evaluate_acceptance`.
    let acceptance_cases: Vec<(&str, Vec<AcceptanceItem>)> = vec![
        ("empty criteria asks owner", vec![]),
        (
            "unmet item asks owner",
            vec![AcceptanceItem {
                id: "c1".into(),
                text: "criterion".into(),
                status: AcceptanceStatus::Unmet,
                evidence: "failed".into(),
            }],
        ),
        (
            "unverified item asks owner",
            vec![AcceptanceItem {
                id: "c1".into(),
                text: "criterion".into(),
                status: AcceptanceStatus::Unverified,
                evidence: "not run".into(),
            }],
        ),
        (
            "all met closes",
            vec![AcceptanceItem {
                id: "c1".into(),
                text: "criterion".into(),
                status: AcceptanceStatus::Met,
                evidence: "verified via public path".into(),
            }],
        ),
    ];

    for (label, items) in acceptance_cases {
        let rust_action = evaluate_acceptance(&items);
        let want = expected_token(&rust_action);
        let result = run_next_script(&json!({ "mode": "acceptance", "items": items }));
        assert_eq!(result["status"], "ok", "{label}: {result}");
        assert_eq!(
            result["outputs"]["token"].as_str(),
            Some(want),
            "{label}: rust={rust_action:?}, js={result}"
        );
    }

    // closingFixPath integration: changedBehavior=true forces row 5 (`review`).
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let closing_path = std::env::temp_dir().join(format!(
        "collide-closing-fix-{}-{n}.json",
        std::process::id()
    ));
    std::fs::write(&closing_path, r#"{"changedBehavior":true}"#).unwrap();
    let result = run_next_script(&json!({
        "state": {
            "round": 2,
            "budget": 5,
            "clean_rounds_required": 1,
            "consecutive_clean_rounds": 1,
            "closing_fix_done": false,
            "closing_fix_changed_behavior": false,
            "closing_fix_reviewed": false,
            "last_round_findings": []
        },
        "closingFixPath": closing_path.to_str().unwrap()
    }));
    let _ = std::fs::remove_file(&closing_path);
    assert_eq!(result["outputs"]["token"], "review");
}

#[test]
fn collide_prompt_snapshots_match_and_review_prompt_follows_guide() {
    let manifest = load_manifest();
    let snap_dir = repo_path("core/tests/snapshots/collide_prompts");

    for (name, rel) in &manifest.prompts {
        let actual = std::fs::read_to_string(pack_dir().join(rel))
            .unwrap_or_else(|e| panic!("prompt `{name}` missing ({rel}): {e}"));
        let snap_path = snap_dir.join(format!("{name}.md"));
        let expected = std::fs::read_to_string(&snap_path)
            .unwrap_or_else(|e| panic!("snapshot missing ({}): {e}", snap_path.display()));
        assert_eq!(
            actual,
            expected,
            "prompt `{name}` drifted from snapshot {}",
            snap_path.display()
        );
    }

    let review_prompt = std::fs::read_to_string(pack_dir().join("prompts/review.md")).unwrap();
    let expected_blocking = concat!(
        "A finding is blocking only when all three hold:\n\n",
        "1. It is a defect in product behavior. Tests, coverage, wording, docs and style are never blocking.\n",
        "2. It is in the change's range: code the chain changed, or must change to meet its acceptance criteria.\n",
        "3. It has a producer: product code, named by file and symbol, that can feed the input that triggers it. A\n",
        "   contrived input that no product code produces is not blocking.\n\n",
        "Everything else is non-blocking, however true. Unmet acceptance is not a blocking finding; the acceptance check\n",
        "catches it (rule 2)."
    );
    assert!(
        review_prompt.contains(expected_blocking),
        "review.md must carry the blocking test word for word from docs/REVIEW_STRATEGY_BEST_PRACTICES.md"
    );
    for section in [
        "### Verdict",
        "### Findings",
        "### Acceptance",
        "### Checks run",
    ] {
        assert!(
            review_prompt.contains(section),
            "review.md missing required section `{section}`"
        );
    }
    let lower = review_prompt.to_ascii_lowercase();
    for forbidden in [
        "close the chain",
        "final round",
        "last round",
        "could close",
    ] {
        assert!(
            !lower.contains(forbidden),
            "review.md must never state stakes (`{forbidden}`)"
        );
    }
}

#[test]
fn adjudicate_prompt_carries_the_launch_clean_rounds() {
    let manifest = load_manifest();
    let text = std::fs::read_to_string(pack_dir().join(&manifest.prompts["adjudicate"])).unwrap();
    let given = [("clean_rounds".to_string(), json!(2))].into();
    let launch = collide_core::prompt::resolve_launch(&manifest.launch, &given).unwrap();
    let values = collide_core::prompt::PromptValues {
        launch: &launch,
        round: 1,
        instance: None,
        phase_dir: "/run/adj",
    };
    let body = collide_core::prompt::PromptBody::Template(&text);
    let rendered = collide_core::prompt::phase_instruction(body, &values).unwrap();
    assert!(rendered.contains("\"clean_rounds_required\": 2,"));
}
