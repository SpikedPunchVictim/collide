//! The Optimize… contract (ts-0448-az; 0.11; notes 24, 27 and 28): the checked shape of an Optimize agent's options,
//! its RPC params/result/outcome types, and strict parsing of the agent's JSON answer.
//!
//! Pure types and checks only; no process starts here.

use crate::agent::{Money, UsageQuality};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The default spend cap for an Optimize run when neither the repo nor the agent entry sets one, in US dollars.
pub const DEFAULT_OPTIMIZE_BUDGET_USD: f64 = 0.50;

/// The default wall-clock time limit for an Optimize run when no layer sets `timeout_s`, in seconds (5 minutes).
pub const DEFAULT_OPTIMIZE_TIMEOUT_S: u64 = 300;

fn default_true() -> bool {
    true
}

/// One proposed way to speed up a step, in the checked shape Optimize requires.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptimizeOption {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    pub how: String,
    pub effort: String,
    pub saving: String,
    pub risk: String,
    pub sources: Vec<String>,
}

/// The checked shape of the Optimize agent's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptimizeAnswer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub options: Vec<OptimizeOption>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// `run.optimize` params: ask the board's Claude agent how to save time on one row of a run's breakdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunOptimizeParams {
    pub board: String,
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    pub step: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    /// Lifts the default/user spend cap. A repo's `ask.budget_usd` still applies (0.7).
    #[serde(default)]
    pub no_spend_cap: bool,
    /// Lifts the time limit so the research runs until done, stopped, or stopped by a budget.
    #[serde(default)]
    pub no_time_limit: bool,
    #[serde(default = "default_true")]
    pub web_search: bool,
}

/// `run.optimize` result, returned once the background research has started.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunOptimizeResult {
    pub optimize_id: String,
    pub agent: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default)]
    pub budget_from_repo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_s: Option<u64>,
    pub web_search: bool,
    pub facts: String,
}

/// `run.optimize_cancel` params. Cancelling an id that already ended is ignored and returns `Ack`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunOptimizeCancelParams {
    pub optimize_id: String,
}

/// What an Optimize run cost. Unreported cost is never coerced to zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum OptimizeCost {
    Reported { cost: Money },
    NotReported {},
}

/// How an Optimize run ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum OptimizeEnd {
    Finished { answer: OptimizeAnswer },
    /// The agent finished, but its reply did not fit [`OptimizeAnswer`].
    InvalidAnswer { problem: String, raw_text: String },
    Cancelled {},
    TimedOut { after_s: u64 },
    StoppedAtBudget { budget: Money },
    Failed { text: String },
}

/// Payload of the `run.optimize_done` notification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OptimizeOutcome {
    pub optimize_id: String,
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    pub step: String,
    pub end: OptimizeEnd,
    pub cost: OptimizeCost,
    pub quality: UsageQuality,
    pub duration_ms: u64,
    pub files_read: u64,
    pub web_searches: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<f64>,
    #[serde(default)]
    pub budget_from_repo: bool,
}

/// Extracts JSON text if the entire trimmed reply is wrapped in a single markdown code fence.
fn unwrap_json_fence(trimmed: &str) -> &str {
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    let Some(newline) = rest.find('\n') else {
        return trimmed;
    };
    let lang = rest[..newline].trim();
    if !lang.is_empty() && !lang.eq_ignore_ascii_case("json") {
        return trimmed;
    }
    let body = &rest[newline + 1..];
    let Some(stripped) = body.strip_suffix("```") else {
        return trimmed;
    };
    stripped.trim()
}

fn check_non_empty(label: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{label} must not be empty"));
    }
    Ok(())
}

/// Parses and validates an Optimize agent's final reply against [`OptimizeAnswer`].
pub fn parse_optimize_answer(raw: &str) -> Result<OptimizeAnswer, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("the agent returned an empty answer".to_string());
    }
    let candidate = unwrap_json_fence(trimmed);
    let answer: OptimizeAnswer = serde_json::from_str(candidate)
        .map_err(|error| format!("the answer did not match the optimize schema: {error}"))?;
    if let Some(summary) = &answer.summary {
        check_non_empty("summary", summary)?;
    }
    if answer.options.is_empty() && answer.summary.is_none() {
        return Err("the answer has no options and no summary".to_string());
    }
    for (idx, source) in answer.sources.iter().enumerate() {
        check_non_empty(&format!("sources[{}]", idx + 1), source)?;
    }
    for (idx, option) in answer.options.iter().enumerate() {
        let n = idx + 1;
        if let Some(id) = &option.id {
            check_non_empty(&format!("option {n} id"), id)?;
        }
        check_non_empty(&format!("option {n} title"), &option.title)?;
        check_non_empty(&format!("option {n} how"), &option.how)?;
        check_non_empty(&format!("option {n} effort"), &option.effort)?;
        check_non_empty(&format!("option {n} saving"), &option.saving)?;
        check_non_empty(&format!("option {n} risk"), &option.risk)?;
        for (sidx, source) in option.sources.iter().enumerate() {
            check_non_empty(&format!("option {n} sources[{}]", sidx + 1), source)?;
        }
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_json() -> &'static str {
        r#"{
            "summary": "Cargo builds take most of the step.",
            "options": [
                {
                    "id": "opt-1",
                    "title": "Run targeted test files in Build",
                    "how": "Use `--test <name>` in Build and keep the full suite for Review.",
                    "effort": "Small",
                    "saving": "about 5 min a phase",
                    "risk": "A test outside the touched area fails later in Review.",
                    "sources": ["https://doc.rust-lang.org/cargo/commands/cargo-test.html"]
                }
            ],
            "sources": ["https://doc.rust-lang.org/cargo/commands/cargo-test.html"]
        }"#
    }

    #[test]
    fn parses_a_valid_answer_and_fenced_json() {
        let direct = parse_optimize_answer(valid_json()).expect("valid JSON");
        assert_eq!(direct.options.len(), 1);
        assert_eq!(direct.options[0].effort, "Small");
        assert_eq!(direct.options[0].saving, "about 5 min a phase");

        let fenced = format!("```json\n{}\n```", valid_json());
        assert_eq!(parse_optimize_answer(&fenced).expect("fenced JSON"), direct);
    }

    #[test]
    fn rejects_empty_non_json_unknown_fields_and_missing_required_fields() {
        assert!(parse_optimize_answer("").is_err());
        assert!(parse_optimize_answer("Try running fewer tests.").is_err());
        assert!(parse_optimize_answer(r#"{"options":[]}"#).is_err());
        assert!(parse_optimize_answer(r#"{"options":[],"extra":true}"#).is_err());
        assert!(
            parse_optimize_answer(
                r#"{"options":[{"title":"A","how":"B","effort":"S","saving":"1s","risk":"low"}]}"#
            )
            .is_err(),
            "missing sources field must fail"
        );
        assert!(
            parse_optimize_answer(
                r#"{"options":[{"title":"A","how":"B","effort":"S","saving":"1s","risk":"low","sources":[""]}]}"#
            )
            .is_err(),
            "blank source must fail"
        );
        assert!(
            parse_optimize_answer(
                r#"{"options":[{"title":"A","how":"B","effort":"  ","saving":"1s","risk":"low","sources":[]}]}"#
            )
            .is_err(),
            "blank effort must fail"
        );
        assert!(
            parse_optimize_answer(
                r#"{"options":[{"title":"A","how":"B","effort":"S","saving":"1s","risk":"low","sources":[],"bogus":1}]}"#
            )
            .is_err(),
            "unknown option field must fail"
        );
    }

    #[test]
    fn allows_empty_options_when_summary_explains_why() {
        let parsed = parse_optimize_answer(r#"{"summary":"No faster way found.","options":[]}"#)
            .expect("valid summary-only answer");
        assert!(parsed.options.is_empty());
        assert_eq!(parsed.summary.as_deref(), Some("No faster way found."));
    }

    #[test]
    fn params_default_web_search_on_and_lifts_off() {
        let params: RunOptimizeParams =
            serde_json::from_str(r#"{"board":"b","run":"r","step":"Read"}"#).unwrap();
        assert!(!params.no_spend_cap);
        assert!(!params.no_time_limit);
        assert!(params.web_search);
    }
}
