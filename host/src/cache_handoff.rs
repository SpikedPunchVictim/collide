//! Prompt-cache TTL tracking and deterministic cold-resume handoff notes (ts-0324-rn).
//!
//! Avoids paying 20–80× cold-cache context rewrites when a paused run sits in the Queue past the 1-hour prompt-cache
//! TTL by:
//! 1. Tracking the last prompt-cache write timestamp per live run and projecting [`CacheWindow`] onto waiting Queue
//!    items.
//! 2. Generating a concise, deterministic handoff note (zero model calls) so an expired resume can start a fresh
//!    session with full task, diff, outcome, and owner-answer context instead of replaying a cold transcript.

use collide_core::owner::{CacheWindow, QueueKind};
use collide_core::workflow::OnCold;
use std::collections::HashMap;
use std::sync::Mutex;

/// Standard 1-hour prompt-cache TTL in seconds (measured in `docs/research/tokens-and-context.md`).
pub const PROMPT_CACHE_TTL_SECS: u64 = 3600;

/// Warning threshold in seconds (<10 minutes remaining) highlighted in the Queue UI.
pub const CACHE_WARN_THRESHOLD_SECS: u64 = 600;

/// Tracks the last prompt-cache write timestamp (wall clock ms) per live run.
#[derive(Default)]
pub struct CacheWindowTracker {
    last_write_ms: Mutex<HashMap<String, u64>>,
}

impl CacheWindowTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a prompt-cache write timestamp (wall-clock milliseconds) for `run`.
    pub fn record_write(&self, run: &str, now_ms: u64) {
        self.last_write_ms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(run.to_string(), now_ms);
    }

    /// Removes a finished/discarded run from the tracker.
    pub fn remove(&self, run: &str) {
        self.last_write_ms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(run);
    }

    /// Computes the remaining warm [`CacheWindow`] for `run` at `now_ms`, falling back to `fallback_since_ms` when
    /// no explicit cache-write timestamp was recorded.
    pub fn window_for(&self, run: &str, fallback_since_ms: u64, now_ms: u64) -> CacheWindow {
        let written_ms = self
            .last_write_ms
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(run)
            .copied()
            .unwrap_or(fallback_since_ms);
        cache_window_since(written_ms, now_ms, PROMPT_CACHE_TTL_SECS)
    }
}

/// Computes remaining warm seconds from `written_ms` to `now_ms` under `ttl_secs`.
pub fn cache_window_since(written_ms: u64, now_ms: u64, ttl_secs: u64) -> CacheWindow {
    let elapsed_secs = now_ms.saturating_sub(written_ms) / 1_000;
    let warm_secs_left = ttl_secs.saturating_sub(elapsed_secs);
    CacheWindow {
        warm_secs_left,
        resume_cost: None,
    }
}

/// Whether a later attempt starts a new session in place of resuming: `on_cold: fresh`, and the cache written at
/// `written_ms` has expired at `now_ms`. A session with no known write is resumed.
pub fn starts_fresh(on_cold: OnCold, written_ms: Option<u64>, now_ms: u64) -> bool {
    on_cold == OnCold::Fresh
        && written_ms.is_some_and(|written| {
            cache_window_since(written, now_ms, PROMPT_CACHE_TTL_SECS).warm_secs_left == 0
        })
}

/// True for Queue item kinds tied to a live/paused agent session whose prompt cache can expire while waiting.
pub fn tracks_cache_window(kind: QueueKind) -> bool {
    matches!(
        kind,
        QueueKind::Permission
            | QueueKind::NetworkHost
            | QueueKind::Review
            | QueueKind::BudgetExceeded
            | QueueKind::UsageLimit
            | QueueKind::AskHuman
    )
}

/// Inputs for [`build_cold_handoff_note`], formatted deterministically with zero LLM calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandoffInput {
    pub task_key: String,
    pub task_title: String,
    pub task_goal: String,
    pub branch: String,
    pub diff_summary: String,
    pub prior_outcomes: Vec<String>,
    pub open_question: Option<String>,
    pub owner_answer: String,
}

/// Renders a deterministic cold-resume handoff note so a fresh session picks up cleanly after cache TTL expiry.
pub fn build_cold_handoff_note(input: &HandoffInput) -> String {
    let mut out = String::new();
    out.push_str("# Cold-Resume Handoff (Fresh Session)\n\n");
    out.push_str(
        "The prior session's prompt cache expired while waiting in the Queue. Continue in this fresh session on the \
         existing worktree and branch.\n\n",
    );
    out.push_str(&format!(
        "## Task\n- **Key**: `{}`\n- **Title**: {}\n- **Branch**: `{}`\n\n",
        input.task_key, input.task_title, input.branch
    ));
    if !input.task_goal.trim().is_empty() {
        out.push_str(&format!("### Goal\n{}\n\n", input.task_goal.trim()));
    }
    out.push_str("## Work Already on This Branch\n");
    if input.diff_summary.trim().is_empty() {
        out.push_str("- No committed diff yet.\n\n");
    } else {
        out.push_str(input.diff_summary.trim());
        out.push_str("\n\n");
    }
    if !input.prior_outcomes.is_empty() {
        out.push_str("## Prior Phase / Tool Outcomes\n");
        for outcome in &input.prior_outcomes {
            out.push_str(&format!("- {outcome}\n"));
        }
        out.push('\n');
    }
    if let Some(question) = input
        .open_question
        .as_deref()
        .filter(|q| !q.trim().is_empty())
    {
        out.push_str(&format!("## Waiting Question\n{}\n\n", question.trim()));
    }
    out.push_str(&format!(
        "## Owner Instruction / Answer\n{}\n",
        input.owner_answer.trim()
    ));
    out
}

/// Renders a deterministic handoff note for a finished run so the Desk can read ids, diff, and outcome from disk
/// without putting task text into the Desk's input (ts-0462-ap; zero model calls).
pub fn build_run_handoff_note(input: &HandoffInput, run_id: &str, outcome: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Run Handoff (`{run_id}`)\n\n"));
    out.push_str(&format!("- **Outcome**: {outcome}\n"));
    out.push_str(&format!("- **Task**: `{}`\n", input.task_key));
    if !input.task_title.trim().is_empty() {
        out.push_str(&format!("- **Title**: {}\n", input.task_title.trim()));
    }
    out.push_str(&format!("- **Branch**: `{}`\n\n", input.branch));
    if !input.task_goal.trim().is_empty() {
        out.push_str(&format!("## Goal\n{}\n\n", input.task_goal.trim()));
    }
    out.push_str("## Work on This Branch\n");
    if input.diff_summary.trim().is_empty() {
        out.push_str("- No committed diff yet.\n\n");
    } else {
        out.push_str(input.diff_summary.trim());
        out.push_str("\n\n");
    }
    if !input.prior_outcomes.is_empty() {
        out.push_str("## Outcomes\n");
        for outcome in &input.prior_outcomes {
            out.push_str(&format!("- {outcome}\n"));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_counts_down_and_clamps_at_zero_on_expiry() {
        let tracker = CacheWindowTracker::new();
        let t0 = 1_000_000_000u64;
        tracker.record_write("run-1", t0);

        let after_10m = tracker.window_for("run-1", 0, t0 + 600_000);
        assert_eq!(after_10m.warm_secs_left, 3000);

        let after_55m = tracker.window_for("run-1", 0, t0 + 3_300_000);
        assert_eq!(after_55m.warm_secs_left, 300);
        assert!(after_55m.warm_secs_left < CACHE_WARN_THRESHOLD_SECS);

        let expired = tracker.window_for("run-1", 0, t0 + 4_000_000);
        assert_eq!(expired.warm_secs_left, 0);

        // Falls back to `since_ms` when untracked.
        let fallback = tracker.window_for("run-unknown", t0, t0 + 120_000);
        assert_eq!(fallback.warm_secs_left, 3480);
    }

    #[test]
    fn a_session_is_replaced_only_for_on_cold_fresh_after_the_cache_expired() {
        let written = 1_000_000_000u64;
        let at = |secs: u64| written + secs * 1_000;
        let ttl = PROMPT_CACHE_TTL_SECS;
        assert!(!starts_fresh(OnCold::Fresh, Some(written), at(ttl - 1)));
        assert!(starts_fresh(OnCold::Fresh, Some(written), at(ttl)));
        assert!(!starts_fresh(OnCold::Resume, Some(written), at(ttl * 2)));
        assert!(!starts_fresh(OnCold::Fresh, None, at(ttl * 2)));
    }

    #[test]
    fn cold_handoff_note_is_deterministic_and_includes_all_sections() {
        let input = HandoffInput {
            task_key: "plan:ts-0324-rn".into(),
            task_title: "Cache countdown and handoff".into(),
            task_goal: "Show TTL countdown and avoid cold transcript rewrite.".into(),
            branch: "collide/run-42".into(),
            diff_summary: "2 files changed: host/src/cache_handoff.rs, app/src/loop/Queue.tsx"
                .into(),
            prior_outcomes: vec!["build: passed unit tests".into()],
            open_question: Some("Should cold resume default to fresh session?".into()),
            owner_answer: "Yes, default to fresh session with an option to resume transcript."
                .into(),
        };
        let a = build_cold_handoff_note(&input);
        let b = build_cold_handoff_note(&input);
        assert_eq!(a, b);
        assert!(a.contains("# Cold-Resume Handoff (Fresh Session)"));
        assert!(a.contains("`plan:ts-0324-rn`"));
        assert!(a.contains("`collide/run-42`"));
        assert!(a.contains("2 files changed"));
        assert!(a.contains("build: passed unit tests"));
        assert!(a.contains("Should cold resume default to fresh session?"));
        assert!(a.contains("Yes, default to fresh session"));
    }

    #[test]
    fn run_handoff_note_records_outcome_ids_and_sections_without_cold_cache_text() {
        let input = HandoffInput {
            task_key: "plan:ts-0462-ap".into(),
            task_title: "Discuss with the Desk".into(),
            task_goal: "Put ids and handoff path in the Desk input.".into(),
            branch: "collide/run-1".into(),
            diff_summary: "1 file changed".into(),
            prior_outcomes: vec!["The last reply:\nDone.".into()],
            open_question: None,
            owner_answer: String::new(),
        };
        let note = build_run_handoff_note(&input, "run-1", "done");
        assert!(note.contains("# Run Handoff (`run-1`)"));
        assert!(note.contains("- **Outcome**: done"));
        assert!(note.contains("- **Task**: `plan:ts-0462-ap`"));
        assert!(note.contains("## Work on This Branch\n1 file changed"));
        assert!(note.contains("## Outcomes\n- The last reply:\nDone."));
        assert!(!note.contains("prompt cache expired"));
    }
}
