//! Pure review-and-fix loop rules from `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` (plan revision 35; Stage 8).
//!
//! Seven rules, one decision function ([`decide`]), one destination per finding:
//! 1. Stop on blocking findings, never on finding counts.
//! 2. Check acceptance before the work closes or lands.
//! 3. Every finding ends in exactly one destination (`fix`, `closing-fix`, `carry`, `dismissed`).
//! 4. Reviewers are fresh, read-only and get one identical brief.
//! 5. The round budget is a backstop; at the budget, ask the owner (who can allow N more rounds).
//! 6. A finding that would undo an earlier decision (`reverses`) goes to the owner.
//! 7. Record `found_by` and `missed_in` on each finding.

use serde::{Deserialize, Serialize};

/// Severity of a review finding (never decides blocking on its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    High,
    Medium,
    Low,
}

/// Adjudicator verdict on a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingVerdict {
    Accepted,
    Dismissed,
}

/// The single destination assigned to each finding by the adjudicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FindingDestination {
    Fix,
    ClosingFix,
    Carry,
    Dismissed,
}

/// One adjudicated review finding (all fields from `docs/REVIEW_STRATEGY_BEST_PRACTICES.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewFinding {
    pub id: String,
    pub claim: String,
    pub evidence: String,
    pub severity: Severity,
    pub blocking: bool,
    pub producer: String,
    pub found_by: Vec<String>,
    pub verdict: FindingVerdict,
    pub destination: FindingDestination,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverses: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missed_in: Option<u32>,
}

/// Status of one acceptance criterion item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AcceptanceStatus {
    Met,
    Unmet,
    Unverified,
}

/// One acceptance check entry against a bullet of `## Success criteria`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptanceItem {
    pub id: String,
    pub text: String,
    pub status: AcceptanceStatus,
    pub evidence: String,
}

/// Why the review loop asks the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewAskCause {
    /// An accepted finding sets `reverses` (would undo an earlier decision or owner ruling).
    Reversal { finding_ids: Vec<String> },
    /// Blocking findings remain at or past `round >= budget`.
    Budget { round: u32, budget: u32 },
    /// Acceptance found unmet or unverified items.
    UnmetAcceptance { item_ids: Vec<String> },
    /// Task has no success criteria to check; acceptance never passes by default.
    MissingCriteria,
}

/// Next step chosen by [`decide`] or [`evaluate_acceptance`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewAction {
    Fix,
    ClosingFix,
    Review,
    Acceptance,
    Done,
    Ask(ReviewAskCause),
}

/// Current state of a review chain, fed into [`decide`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewChainState {
    pub round: u32,
    pub budget: u32,
    pub clean_rounds_required: u32,
    pub consecutive_clean_rounds: u32,
    pub closing_fix_done: bool,
    pub closing_fix_changed_behavior: bool,
    pub closing_fix_reviewed: bool,
    pub last_round_findings: Vec<ReviewFinding>,
}

impl ReviewChainState {
    /// "Allow N more rounds" at a budget pause raises the budget by `n`.
    pub fn allow_more_rounds(&mut self, n: u32) {
        self.budget = self.budget.saturating_add(n);
    }

    /// Records the end of a review round, updating `consecutive_clean_rounds` and `closing_fix_reviewed`.
    pub fn record_round(&mut self, round: u32, findings: Vec<ReviewFinding>) {
        let has_blocking = findings
            .iter()
            .any(|f| f.verdict == FindingVerdict::Accepted && f.blocking);
        self.round = round;
        if has_blocking {
            self.consecutive_clean_rounds = 0;
        } else {
            self.consecutive_clean_rounds = self.consecutive_clean_rounds.saturating_add(1);
        }
        if self.closing_fix_done {
            self.closing_fix_reviewed = true;
        }
        self.last_round_findings = findings;
    }

    /// Records completion of the single allowed closing fix.
    pub fn record_closing_fix(&mut self, changed_behavior: bool) {
        self.closing_fix_done = true;
        self.closing_fix_changed_behavior = changed_behavior;
        self.closing_fix_reviewed = false;
    }
}

/// The seven-row decision table from `docs/REVIEW_STRATEGY_BEST_PRACTICES.md`.
///
/// The first matching row wins:
/// 1. Accepted finding with `reverses` set -> `Ask(Reversal)`
/// 2. Accepted blocking finding and `round >= budget` -> `Ask(Budget)`
/// 3. Accepted blocking finding -> `Fix`
/// 4. No closing fix yet and some accepted finding has destination `ClosingFix` -> `ClosingFix`
/// 5. Closing fix changed product behavior and no round has reviewed it yet -> `Review`
/// 6. `consecutive_clean_rounds < clean_rounds_required` -> `Review`
/// 7. Otherwise -> `Acceptance`
pub fn decide(state: &ReviewChainState) -> ReviewAction {
    let reversals: Vec<String> = state
        .last_round_findings
        .iter()
        .filter(|f| f.verdict == FindingVerdict::Accepted && f.reverses.is_some())
        .map(|f| f.id.clone())
        .collect();
    if !reversals.is_empty() {
        return ReviewAction::Ask(ReviewAskCause::Reversal {
            finding_ids: reversals,
        });
    }

    let has_blocking = state
        .last_round_findings
        .iter()
        .any(|f| f.verdict == FindingVerdict::Accepted && f.blocking);
    if has_blocking {
        if state.round >= state.budget {
            return ReviewAction::Ask(ReviewAskCause::Budget {
                round: state.round,
                budget: state.budget,
            });
        }
        return ReviewAction::Fix;
    }

    let has_closing_fix = state.last_round_findings.iter().any(|f| {
        f.verdict == FindingVerdict::Accepted && f.destination == FindingDestination::ClosingFix
    });
    if !state.closing_fix_done && has_closing_fix {
        return ReviewAction::ClosingFix;
    }

    if state.closing_fix_done && state.closing_fix_changed_behavior && !state.closing_fix_reviewed {
        return ReviewAction::Review;
    }

    if state.consecutive_clean_rounds < state.clean_rounds_required {
        return ReviewAction::Review;
    }

    ReviewAction::Acceptance
}

/// Evaluates acceptance items before closing or landing (rule 2).
///
/// Empty criteria always goes to `Ask(MissingCriteria)` — never passes by default.
pub fn evaluate_acceptance(items: &[AcceptanceItem]) -> ReviewAction {
    if items.is_empty() {
        return ReviewAction::Ask(ReviewAskCause::MissingCriteria);
    }
    let unmet: Vec<String> = items
        .iter()
        .filter(|item| item.status != AcceptanceStatus::Met)
        .map(|item| item.id.clone())
        .collect();
    if unmet.is_empty() {
        ReviewAction::Done
    } else {
        ReviewAction::Ask(ReviewAskCause::UnmetAcceptance { item_ids: unmet })
    }
}

/// Summary of the diff under review, used for both deterministic review briefs and CEL `when:` scope routing
/// (ts-0323-pj).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DiffScope {
    pub base_commit: String,
    pub head_commit: String,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub files: u64,
    pub paths: Vec<String>,
}

impl DiffScope {
    /// Total lines added plus removed.
    pub fn lines_changed(&self) -> u64 {
        self.lines_added.saturating_add(self.lines_removed)
    }

    /// True when at least one file changed and every changed path is documentation or planning text.
    pub fn is_docs_only(&self) -> bool {
        !self.paths.is_empty() && self.paths.iter().all(|p| is_doc_path(p))
    }

    /// True when at least one file changed and every changed path is a test file.
    pub fn is_tests_only(&self) -> bool {
        !self.paths.is_empty() && self.paths.iter().all(|p| is_test_path(p))
    }

    /// Encodes the diff scope for CEL `when:` evaluation (`diff.linesChanged`, `diff.files`, `diff.paths`,
    /// `diff.docsOnly`, `diff.testsOnly`).
    pub fn to_cel_value(&self) -> serde_json::Value {
        serde_json::json!({
            "base": self.base_commit,
            "head": self.head_commit,
            "linesAdded": self.lines_added,
            "linesRemoved": self.lines_removed,
            "linesChanged": self.lines_changed(),
            "files": self.files,
            "paths": self.paths,
            "docsOnly": self.is_docs_only(),
            "testsOnly": self.is_tests_only(),
        })
    }
}

fn is_doc_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.starts_with("docs/")
        || lower.starts_with(".collide/planning/")
        || lower.ends_with(".md")
        || lower.ends_with(".mdx")
        || lower.ends_with(".txt")
        || lower.ends_with(".rst")
}

fn is_test_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.contains("/test/")
        || lower.contains("/tests/")
        || lower.contains("/__tests__/")
        || lower.starts_with("test/")
        || lower.starts_with("tests/")
        || lower.contains(".test.")
        || lower.contains(".spec.")
        || lower.ends_with("_test.rs")
        || lower.ends_with("_test.go")
}

/// Outcome of one deterministic fast-fail check (typecheck, lint, `collide-checks`, unit tests).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckSummary {
    pub name: String,
    pub command: String,
    pub passed: bool,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output_excerpt: String,
}

/// Fast-fail gate before fan-out LLM review (ts-0323-pj): if any deterministic check failed, short-circuits directly
/// to [`ReviewAction::Fix`] without paying reviewer turns. Returns `None` when all checks passed.
pub fn fast_fail_before_review(checks: &[CheckSummary]) -> Option<ReviewAction> {
    if checks.iter().any(|c| !c.passed) {
        Some(ReviewAction::Fix)
    } else {
        None
    }
}

/// Inputs to [`build_review_brief`], producing one deterministic, identical brief for every fresh read-only reviewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewBriefInput {
    pub task_id: String,
    pub task_title: String,
    pub task_body: String,
    pub round: u32,
    pub diff: DiffScope,
    pub checks: Vec<CheckSummary>,
    pub dismissed_findings: Vec<ReviewFinding>,
    pub owner_rulings: Vec<String>,
}

/// Renders a deterministic review brief in Markdown from task text, git diff range/scope, check results, prior
/// dismissed findings, and owner rulings (no LLM turn required; preserves Rule 4 of
/// `docs/REVIEW_STRATEGY_BEST_PRACTICES.md`).
pub fn build_review_brief(input: &ReviewBriefInput) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "# Review Brief — Round {}\n\n",
        input.round.max(1)
    ));
    out.push_str(&format!(
        "## Task\n- **ID**: `{}`\n- **Title**: {}\n\n",
        input.task_id, input.task_title
    ));
    if !input.task_body.trim().is_empty() {
        out.push_str(input.task_body.trim());
        out.push_str("\n\n");
    }

    out.push_str("## Diff Scope\n");
    out.push_str(&format!(
        "- **Range**: `{}..{}`\n- **Stats**: {} file(s), +{} / -{} ({} lines changed)\n",
        input.diff.base_commit,
        input.diff.head_commit,
        input.diff.files,
        input.diff.lines_added,
        input.diff.lines_removed,
        input.diff.lines_changed()
    ));
    if !input.diff.paths.is_empty() {
        out.push_str("- **Changed files**:\n");
        for path in &input.diff.paths {
            out.push_str(&format!("  - `{path}`\n"));
        }
    }
    out.push('\n');

    out.push_str("## Deterministic Checks\n");
    if input.checks.is_empty() {
        out.push_str("- None recorded.\n\n");
    } else {
        for check in &input.checks {
            let status = if check.passed { "PASS" } else { "FAIL" };
            out.push_str(&format!(
                "- **[{}]** `{}` (`{}` · {}ms)\n",
                status, check.name, check.command, check.duration_ms
            ));
            if !check.output_excerpt.trim().is_empty() {
                out.push_str(&format!("  > {}\n", check.output_excerpt.trim()));
            }
        }
        out.push('\n');
    }

    if !input.dismissed_findings.is_empty() {
        out.push_str("## Prior Dismissed Findings (do not re-raise without new evidence)\n");
        for finding in &input.dismissed_findings {
            out.push_str(&format!(
                "- `{}` ({}): {} — {}\n",
                finding.id, finding.producer, finding.claim, finding.evidence
            ));
        }
        out.push('\n');
    }

    if !input.owner_rulings.is_empty() {
        out.push_str("## Owner Rulings\n");
        for ruling in &input.owner_rulings {
            out.push_str(&format!("- {ruling}\n"));
        }
        out.push('\n');
    }

    out
}

/// Attribution for one reviewer instance in a fan-out review round (ts-0330-hq).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewerParticipant {
    /// Fan-out instance label (e.g. `"A"`, `"B"`).
    pub reviewer_id: String,
    /// Adapter / agent kind (e.g. `"claude"`, `"codex"`, `"gemini"`).
    pub agent: String,
    /// Concrete model identifier recorded for this reviewer (e.g. `"claude-sonnet-4-6"`, `"o3"`, `"gemini-2.5-pro"`).
    pub model: String,
}

impl ReviewerParticipant {
    /// Canonical attribution tag recorded in `found_by` (e.g. `"B:codex/o3"`).
    pub fn attribution_label(&self) -> String {
        format!("{}:{}/{}", self.reviewer_id, self.agent, self.model)
    }
}

/// Structured round record capturing mixed-model reviewer participation and adjudicated findings with `found_by`
/// model attribution (ts-0330-hq).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRoundRecord {
    pub round: u32,
    pub reviewers: Vec<ReviewerParticipant>,
    pub findings: Vec<ReviewFinding>,
}

impl ReviewRoundRecord {
    /// Builds a round record from fan-out reviewer metadata and adjudicated findings, normalizing any `found_by`
    /// entries that reference a `reviewer_id` (such as `"A"` or `"B"`) into canonical `reviewer_id:agent/model`
    /// attribution tags while deduplicating in order.
    pub fn from_fanout(
        round: u32,
        reviewers: Vec<ReviewerParticipant>,
        findings: Vec<ReviewFinding>,
    ) -> Self {
        let lookup: std::collections::BTreeMap<&str, String> = reviewers
            .iter()
            .map(|r| (r.reviewer_id.as_str(), r.attribution_label()))
            .collect();

        let findings = findings
            .into_iter()
            .map(|mut finding| {
                let mut normalized = Vec::with_capacity(finding.found_by.len());
                for entry in finding.found_by {
                    let attributed = lookup.get(entry.as_str()).cloned().unwrap_or(entry);
                    if !normalized.contains(&attributed) {
                        normalized.push(attributed);
                    }
                }
                finding.found_by = normalized;
                finding
            })
            .collect();

        Self {
            round,
            reviewers,
            findings,
        }
    }
}
