//! Custom workflows proposed from a plain-words request (ts-0499-dk) and reusable saved workflows (ts-0505-rw).
//!
//! Enforces that generated workflows cannot loosen sandbox, guard mode, allowed hosts, or trust; requires every model
//! alias to resolve explicitly (never guessed); and strips grants when saving a workflow template for reuse.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Keys a request-generated workflow may never set because they loosen security or trust limits.
pub const FORBIDDEN_LIMIT_KEYS: [&str; 6] = [
    "sandbox",
    "guard_mode",
    "allow_hosts",
    "allowed_hosts",
    "trust",
    "bypass_permissions",
];

/// One step in a request-made workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestStep {
    pub name: String,
    pub model_alias: String,
    pub instruction: String,
    #[serde(default)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

/// A workflow proposed for a user's request before they press Start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestWorkflow {
    pub name: String,
    pub steps: Vec<RequestStep>,
    /// Variables like `tasks`, `feature`, `branch` extracted for reuse.
    #[serde(default)]
    pub params: Vec<String>,
    /// Last run summary shown when reusing a saved workflow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_outcome: Option<String>,
    /// Ephemeral launch grants (never persisted when saved!).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grants: Vec<String>,
}

/// Validates a request-made workflow against forbidden limit-loosening keys and known model aliases.
pub fn validate_request_workflow(
    workflow: &RequestWorkflow,
    known_aliases: &BTreeSet<String>,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if workflow.name.trim().is_empty() {
        errors.push("workflow name cannot be empty".to_string());
    }
    if workflow.steps.is_empty() {
        errors.push("workflow must have at least one step".to_string());
    }
    for step in &workflow.steps {
        for key in FORBIDDEN_LIMIT_KEYS {
            if step.extra.contains_key(key) {
                errors.push(format!(
                    "step `{}` cannot set `{key}` (would loosen a limit)",
                    step.name
                ));
            }
        }
        if !known_aliases.contains(&step.model_alias) {
            errors.push(format!(
                "step `{}` names unknown model alias `{}`",
                step.name, step.model_alias
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Produces a reusable template copy with all ephemeral launch grants stripped (`ts-0505-rw`).
pub fn to_saved_template(workflow: &RequestWorkflow, new_name: &str) -> RequestWorkflow {
    let mut saved = workflow.clone();
    saved.name = new_name.trim().to_string();
    saved.grants.clear();
    saved
}

/// Substitutes `{{param}}` placeholders in step instructions, failing if any declared param is missing.
pub fn fill_template(
    template: &RequestWorkflow,
    values: &BTreeMap<String, String>,
) -> Result<RequestWorkflow, Vec<String>> {
    let missing: Vec<String> = template
        .params
        .iter()
        .filter(|p| !values.contains_key(*p))
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Err(missing
            .into_iter()
            .map(|p| format!("missing value for `{p}`"))
            .collect());
    }
    let mut filled = template.clone();
    filled.grants.clear();
    for step in &mut filled.steps {
        for (key, value) in values {
            step.instruction = step.instruction.replace(&format!("{{{{{key}}}}}"), value);
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_limit_loosening_keys_and_unknown_aliases() {
        let mut extra = BTreeMap::new();
        extra.insert("sandbox".into(), serde_json::json!("off"));
        let wf = RequestWorkflow {
            name: "custom".into(),
            steps: vec![RequestStep {
                name: "build".into(),
                model_alias: "mystery".into(),
                instruction: "Implement {{feature}}".into(),
                extra,
            }],
            params: vec!["feature".into()],
            last_outcome: None,
            grants: vec!["push:github.com".into()],
        };
        let known = BTreeSet::from(["fast".to_string(), "strong".to_string()]);
        let errs = validate_request_workflow(&wf, &known).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("sandbox")));
        assert!(errs.iter().any(|e| e.contains("mystery")));
    }

    #[test]
    fn saves_without_grants_and_fills_required_params() {
        let wf = RequestWorkflow {
            name: "one-off".into(),
            steps: vec![RequestStep {
                name: "build".into(),
                model_alias: "fast".into(),
                instruction: "Ship {{feature}} on {{branch}}".into(),
                extra: BTreeMap::new(),
            }],
            params: vec!["feature".into(), "branch".into()],
            last_outcome: Some("ended done ($0.40)".into()),
            grants: vec!["push:github.com".into()],
        };
        let saved = to_saved_template(&wf, "ship-feature");
        assert!(saved.grants.is_empty());
        assert_eq!(saved.name, "ship-feature");
        assert!(fill_template(&saved, &BTreeMap::from([("feature".into(), "auth".into())])).is_err());
        let filled = fill_template(
            &saved,
            &BTreeMap::from([("feature".into(), "auth".into()), ("branch".into(), "main".into())]),
        )
        .unwrap();
        assert_eq!(filled.steps[0].instruction, "Ship auth on main");
    }
}
