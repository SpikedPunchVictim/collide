//! Custom workflows proposed from a plain-words request (ts-0499-dk) and reusable saved workflows (ts-0505-rw).
//!
//! Enforces that generated workflows cannot loosen sandbox, guard mode, allowed hosts, trust, or smuggle grants
//! (recursively across normalized keys); requires every model alias to resolve explicitly (never guessed); and strips
//! grants when saving a workflow template for reuse.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Normalized keys (lowercase, `_` and `-` removed) that a request-generated workflow may never set.
pub const FORBIDDEN_LIMIT_KEYS: [&str; 7] = [
    "sandbox",
    "guardmode",
    "allowhosts",
    "allowedhosts",
    "trust",
    "bypasspermissions",
    "grants",
];

fn normalize_key(key: &str) -> String {
    key.chars()
        .filter(|c| *c != '_' && *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn find_forbidden_keys(value: &serde_json::Value, path: &str, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let norm = normalize_key(k);
                let field_path = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                if FORBIDDEN_LIMIT_KEYS.contains(&norm.as_str()) {
                    out.push(field_path.clone());
                }
                find_forbidden_keys(v, &field_path, out);
            }
        }
        serde_json::Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                find_forbidden_keys(item, &format!("{path}[{idx}]"), out);
            }
        }
        _ => {}
    }
}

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

/// Validates a request-made workflow against forbidden limit-loosening keys (recursively, normalized) and known model
/// aliases.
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
        let mut forbidden = Vec::new();
        for (k, v) in &step.extra {
            let norm = normalize_key(k);
            if FORBIDDEN_LIMIT_KEYS.contains(&norm.as_str()) {
                forbidden.push(k.clone());
            }
            find_forbidden_keys(v, k, &mut forbidden);
        }
        for key in forbidden {
            errors.push(format!(
                "step `{}` cannot set `{key}` (would loosen a limit or embed grants)",
                step.name
            ));
        }
        if step.model_alias.trim().is_empty() {
            errors.push(format!("step `{}` must name a model alias", step.name));
        } else if !known_aliases.contains(&step.model_alias) {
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

/// Checks a YAML workflow written for one request using `collide_core::workflow_check::check_request` (ts-0499-dk).
pub fn check_yaml_request(
    yaml: &str,
    prompts: &BTreeMap<String, String>,
    known_roles: &BTreeSet<String>,
    known_aliases: &BTreeSet<String>,
) -> Result<(), Vec<String>> {
    let workflow: collide_core::workflow::Workflow =
        collide_core::yaml::load_yaml(yaml.as_bytes(), "request")
            .map_err(|err| vec![err.to_string()])?;
    collide_core::workflow_check::check_request(&workflow, prompts, known_roles, known_aliases)
        .map_err(|errors| errors.into_iter().map(|e| e.to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_limit_loosening_keys_nested_variants_grants_and_unknown_aliases() {
        let mut extra = BTreeMap::new();
        extra.insert("Sandbox".into(), serde_json::json!("off"));
        extra.insert(
            "config".into(),
            serde_json::json!({
                "guardMode": "open",
                "nested": [{ "allow-hosts": ["*"] }],
                "grants": ["push:github.com"]
            }),
        );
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
        assert!(errs.iter().any(|e| e.contains("Sandbox")));
        assert!(errs.iter().any(|e| e.contains("guardMode")));
        assert!(errs.iter().any(|e| e.contains("allow-hosts")));
        assert!(errs.iter().any(|e| e.contains("grants")));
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

    #[test]
    fn check_yaml_request_delegates_to_core_check_request() {
        let yaml = "
phases:
  build:
    role: builder
    prompt: build
  review:
    role: reviewer
    prompt: review
";
        let prompts = BTreeMap::from([
            ("build".to_string(), "Implement the feature".to_string()),
            ("review".to_string(), "Check for defects".to_string()),
        ]);
        let roles = BTreeSet::from(["builder".to_string(), "reviewer".to_string()]);
        let models = BTreeSet::from(["fast".to_string(), "strong".to_string()]);
        assert!(check_yaml_request(yaml, &prompts, &roles, &models).is_ok());

        let bad_yaml = "
on_end: [{ op: setStatus }]
phases:
  build:
    role: unknown-role
    prompt: build
";
        let errs = check_yaml_request(bad_yaml, &prompts, &roles, &models).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("on_end")));
        assert!(errs.iter().any(|e| e.contains("unknown-role")));
    }
}
