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
    errors.extend(unfillable_params(workflow));
    // A placeholder nobody declared would never be asked for, and would reach the agent as written.
    for step in &workflow.steps {
        map_placeholders(&step.instruction, |name| {
            if !workflow.params.iter().any(|p| p == name) {
                errors.push(format!(
                    "step `{}` uses `{{{{{name}}}}}`, which is not in `params`",
                    step.name
                ));
            }
            None
        });
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn is_param_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// Declared names that `map_placeholders` would never substitute, so their `{{...}}` would reach the agent as written.
fn unfillable_params(workflow: &RequestWorkflow) -> impl Iterator<Item = String> + '_ {
    workflow
        .params
        .iter()
        .filter(|p| p.is_empty() || !p.chars().all(is_param_char))
        .map(|p| format!("param `{p}` must be ASCII letters, digits, `_` or `-`"))
}

/// Rewrites each `{{name}}` of `text` in one pass, so a value is never read as another placeholder. `name` is ASCII
/// letters, digits, `_` and `-`; any other braces, such as `${{ github.sha }}`, are left as they are.
fn map_placeholders(text: &str, mut value: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        let inner = &rest[open + 2..];
        let len = inner
            .find(|c: char| !is_param_char(c))
            .unwrap_or(inner.len());
        if len == 0 || !inner[len..].starts_with("}}") {
            out.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
            continue;
        }
        let end = open + len + 4;
        out.push_str(&rest[..open]);
        match value(&inner[..len]) {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[open..end]),
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Produces a reusable template copy with all ephemeral launch grants stripped (`ts-0505-rw`).
pub fn to_saved_template(workflow: &RequestWorkflow, new_name: &str) -> RequestWorkflow {
    let mut saved = workflow.clone();
    saved.name = new_name.trim().to_string();
    saved.grants.clear();
    saved
}

/// Substitutes `{{param}}` placeholders in step instructions, failing if a declared or used one has no value, or a
/// declared name can never be substituted.
pub fn fill_template(
    template: &RequestWorkflow,
    values: &BTreeMap<String, String>,
) -> Result<RequestWorkflow, Vec<String>> {
    let unfillable: Vec<String> = unfillable_params(template).collect();
    if !unfillable.is_empty() {
        return Err(unfillable);
    }
    let mut missing: BTreeSet<String> = template
        .params
        .iter()
        .filter(|p| !values.contains_key(*p))
        .cloned()
        .collect();
    let mut filled = template.clone();
    filled.grants.clear();
    for step in &mut filled.steps {
        step.instruction = map_placeholders(&step.instruction, |name| {
            let value = values.get(name).cloned();
            if value.is_none() {
                missing.insert(name.to_string());
            }
            value
        });
    }
    if missing.is_empty() {
        Ok(filled)
    } else {
        Err(missing
            .into_iter()
            .map(|p| format!("missing value for `{p}`"))
            .collect())
    }
}

/// Converts a template name to a safe ASCII filename stem (`[a-z0-9-]+`).
pub fn slugify_template_name(name: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        return Err("workflow name must contain at least one ASCII letter or digit".to_string());
    }
    Ok(out)
}

/// The listed template, other than `name` itself, whose workflow file `name` would overwrite.
pub fn slug_conflict<'a>(listed: impl IntoIterator<Item = &'a str>, name: &str) -> Option<&'a str> {
    let slug = slugify_template_name(name).ok()?;
    listed
        .into_iter()
        .find(|other| *other != name && slugify_template_name(other).is_ok_and(|s| s == slug))
}

/// `text` as the rest of a YAML comment line. A `\r` or a Unicode line break ends a comment as `\n` does, and what
/// follows would be read as YAML, so no saved text may carry one.
fn one_line(text: &str) -> String {
    text.replace(
        |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'),
        " ",
    )
}

/// Renders a saved request template (with grants stripped) as an ordinary YAML workflow file (`ts-0505-rw`).
pub fn to_workflow_yaml(template: &RequestWorkflow) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Saved workflow: {}\n", one_line(&template.name)));
    if !template.params.is_empty() {
        out.push_str(&format!("# params: {}\n", template.params.join(", ")));
    }
    if let Some(outcome) = &template.last_outcome {
        out.push_str(&format!("# last_outcome: {}\n", one_line(outcome)));
    }
    out.push_str("phases:\n");
    let mut taken = BTreeSet::new();
    for (idx, step) in template.steps.iter().enumerate() {
        let mut phase_id =
            slugify_template_name(&step.name).unwrap_or_else(|_| format!("step-{}", idx + 1));
        // Two steps may slug alike, and a repeated key makes the file unreadable.
        while !taken.insert(phase_id.clone()) {
            phase_id = format!("{phase_id}-{}", idx + 1);
        }
        out.push_str(&format!("  {phase_id}:\n"));
        out.push_str("    role: builder\n");
        let prompt_key = format!("step-{}", idx + 1);
        out.push_str(&format!("    prompt: {prompt_key}\n"));
        if !step.model_alias.trim().is_empty() {
            out.push_str(&format!(
                "    # model_alias: {}\n",
                one_line(&step.model_alias)
            ));
        }
        if !step.instruction.trim().is_empty() {
            out.push_str(&format!(
                "    # instruction: {}\n",
                one_line(&step.instruction)
            ));
        }
    }
    out
}

/// Stable content hash of a saved repository workflow file for trust checks (`ts-0505-rw`).
pub fn template_file_hash(yaml: &str) -> u32 {
    crate::git_fetch::fnv1a(yaml)
}

/// Verifies a repository-stored workflow file matches its previously trusted hash (`ts-0505-rw`).
pub fn check_template_trust(yaml: &str, trusted_hash: Option<u32>) -> Result<(), String> {
    let actual = template_file_hash(yaml);
    match trusted_hash {
        Some(expected) if expected == actual => Ok(()),
        Some(_) => Err(
            "repository workflow changed since it was trusted; review diff and trust again"
                .to_string(),
        ),
        None => Err(
            "repository workflow is not trusted yet; review and trust it before running"
                .to_string(),
        ),
    }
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
        assert!(
            fill_template(&saved, &BTreeMap::from([("feature".into(), "auth".into())])).is_err()
        );
        let filled = fill_template(
            &saved,
            &BTreeMap::from([
                ("feature".into(), "auth".into()),
                ("branch".into(), "main".into()),
            ]),
        )
        .unwrap();
        assert_eq!(filled.steps[0].instruction, "Ship auth on main");
    }

    fn one_step(instruction: &str, params: &[&str]) -> RequestWorkflow {
        RequestWorkflow {
            name: "t".into(),
            steps: vec![RequestStep {
                name: "build".into(),
                model_alias: "fast".into(),
                instruction: instruction.into(),
                extra: BTreeMap::new(),
            }],
            params: params.iter().map(|p| p.to_string()).collect(),
            last_outcome: None,
            grants: Vec::new(),
        }
    }

    #[test]
    fn refuses_a_placeholder_that_no_param_declares() {
        let wf = one_step("Ship {{feature}}", &[]);
        let known = BTreeSet::from(["fast".to_string()]);
        let errs = validate_request_workflow(&wf, &known).unwrap_err();
        assert!(errs[0].contains("{{feature}}"));
        let errs = fill_template(&wf, &BTreeMap::new()).unwrap_err();
        assert_eq!(errs, ["missing value for `feature`"]);
    }

    #[test]
    fn refuses_a_param_name_that_cannot_be_substituted() {
        let known = BTreeSet::from(["fast".to_string()]);
        for name in ["", "feature.name", "feature name", "fonctionnalité"] {
            let wf = one_step(&format!("Ship {{{{{name}}}}}"), &[name]);
            let values = BTreeMap::from([(name.to_string(), "auth".to_string())]);
            let expected = format!("param `{name}` must be ASCII letters, digits, `_` or `-`");
            let errs = validate_request_workflow(&wf, &known).unwrap_err();
            assert_eq!(errs, std::slice::from_ref(&expected));
            assert_eq!(fill_template(&wf, &values).unwrap_err(), [expected]);
        }
    }

    #[test]
    fn fills_once_and_leaves_other_braces() {
        let wf = one_step("{{{a}} {{b}} ${{ github.sha }} {{", &["a", "b"]);
        let values = BTreeMap::from([("a".into(), "{{b}}".into()), ("b".into(), "é".into())]);
        let filled = fill_template(&wf, &values).unwrap();
        assert_eq!(filled.steps[0].instruction, "{{{b}} é ${{ github.sha }} {{");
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

    #[test]
    fn saved_workflow_yaml_parses_without_grants_and_detects_trust_drift() {
        let wf = RequestWorkflow {
            name: "Ship Feature!".into(),
            steps: vec![RequestStep {
                name: "Build Task".into(),
                model_alias: "fast".into(),
                instruction: "Implement {{feature}}".into(),
                extra: BTreeMap::new(),
            }],
            params: vec!["feature".into()],
            last_outcome: Some("ended done ($0.40)".into()),
            grants: vec!["push:github.com".into()],
        };
        let saved = to_saved_template(&wf, "Ship Feature!");
        assert_eq!(slugify_template_name(&saved.name).unwrap(), "ship-feature");
        let yaml = to_workflow_yaml(&saved);
        assert!(!yaml.contains("push:github.com"));
        let parsed: collide_core::workflow::Workflow =
            collide_core::yaml::load_yaml(yaml.as_bytes(), "saved").unwrap();
        assert!(parsed.phases.contains("build-task"));

        let trusted = template_file_hash(&yaml);
        assert!(check_template_trust(&yaml, Some(trusted)).is_ok());
        assert!(check_template_trust(&yaml, None).is_err());
        let tampered = format!("{yaml}# extra line\n");
        assert!(check_template_trust(&tampered, Some(trusted)).is_err());
    }

    #[test]
    fn saved_yaml_keeps_text_in_comments_and_phase_keys_unique() {
        let step = |name: &str| RequestStep {
            name: name.into(),
            model_alias: "fast".into(),
            instruction: "go\rexternal:\r- push\u{2028}start: x".into(),
            extra: BTreeMap::new(),
        };
        let yaml = to_workflow_yaml(&RequestWorkflow {
            name: "a\rexternal: []".into(),
            steps: vec![step("Build"), step("build")],
            params: vec![],
            last_outcome: Some("ok\rstart: x".into()),
            grants: vec![],
        });
        assert!(!yaml.contains(['\r', '\u{2028}']));
        let read: collide_core::workflow::Workflow =
            collide_core::yaml::load_yaml(yaml.as_bytes(), "saved").expect("loads");
        assert!(read.external.is_empty() && read.start.is_none());
        assert_eq!(read.phases.iter().count(), 2);
    }

    #[test]
    fn another_name_with_the_same_slug_conflicts_and_the_same_name_does_not() {
        assert_eq!(slug_conflict(["Ship it"], "ship-it"), Some("Ship it"));
        assert_eq!(slug_conflict(["Ship it"], "Ship it"), None);
        assert_eq!(slug_conflict(["Ship it"], "Ship that"), None);
    }
}
