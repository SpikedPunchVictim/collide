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
