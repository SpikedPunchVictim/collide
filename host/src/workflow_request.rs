//! Custom workflows proposed from a plain-words request (ts-0499-dk) and reusable saved workflows (ts-0505-rw).
//!
//! Enforces that generated workflows cannot loosen sandbox, guard mode, allowed hosts, trust, or smuggle grants
//! (recursively across normalized keys); requires every model alias to resolve explicitly (never guessed); and strips
//! grants when saving a workflow template for reuse.

use crate::atomic_write::write_atomically;
use collide_core::owner::{RpcError, code};
use collide_core::yaml_out::to_yaml;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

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

/// The comment that marks a pack as one a save wrote, so a later save may replace it.
pub const SAVED_PACK_HEADER: &str =
    "A workflow saved in Collide. Saving it again under the same name replaces this file.";

/// Why `slug` cannot name a saved workflow's pack: the built-in pack and each root of Collide's own settings are taken.
pub fn check_slug_free(slug: &str) -> Result<(), String> {
    if slug == crate::sources::BUILTIN_WORKFLOWS {
        return Err(format!(
            "`{slug}` is the name of the built-in pack; choose another name"
        ));
    }
    if collide_core::settings_registry::collide_roots().contains(&slug) {
        return Err(format!(
            "`{slug}` is the name of Collide's own settings; choose another name"
        ));
    }
    Ok(())
}

/// The files of a saved workflow's pack, as paths in the pack's folder with their text: `pack.yaml`, then one prompt
/// for each step. The pack and its one workflow are both named `slug`. Each step is a phase with a role of its own,
/// so it keeps its model. Grants are never written.
pub fn to_pack_files(
    template: &RequestWorkflow,
    slug: &str,
) -> Result<Vec<(String, String)>, String> {
    let mut phase_names: Vec<String> = Vec::with_capacity(template.steps.len());
    for (index, step) in template.steps.iter().enumerate() {
        let base = slugify_template_name(&step.name).unwrap_or_else(|_| "step".to_string());
        let mut name = base.clone();
        let mut next = index + 1;
        // `ask_human` and `end` name no phase of their own, and a slug cannot spell the first.
        while name == "end" || phase_names.contains(&name) {
            name = format!("{base}-{next}");
            next += 1;
        }
        phase_names.push(name);
    }

    let mut roles = serde_json::Map::new();
    let mut prompts = serde_json::Map::new();
    let mut phases = serde_json::Map::new();
    let mut files = Vec::with_capacity(template.steps.len() + 1);
    for (index, (step, name)) in template.steps.iter().zip(&phase_names).enumerate() {
        let path = format!("prompts/{name}.md");
        roles.insert(
            name.clone(),
            json!({ "agent": "claude", "model": step.model_alias }),
        );
        prompts.insert(name.clone(), json!(path));
        let mut phase = json!({ "role": name, "prompt": name });
        if let Some(following) = phase_names.get(index + 1) {
            phase["then"] = json!(following);
        }
        phases.insert(name.clone(), phase);
        files.push((path, format!("{}\n", step.instruction.trim_end())));
    }

    let mut workflow = json!({ "start": phase_names.first(), "phases": phases });
    if !template.params.is_empty() {
        workflow["params"] = json!(template.params);
    }
    let manifest = json!({
        "apiVersion": "collide/v0",
        "name": slug,
        "requires": { "agents": ["claude"] },
        "roles": roles,
        "prompts": prompts,
        "workflows": { slug: workflow },
    });
    let yaml = to_yaml(&manifest, SAVED_PACK_HEADER).map_err(|error| error.to_string())?;
    files.insert(0, ("pack.yaml".to_string(), yaml));
    Ok(files)
}

/// Why [`write_saved_pack`] wrote nothing, or stopped.
#[derive(Debug)]
pub enum PackWriteError {
    /// A pack is in the folder already.
    Exists(String),
    Failed(String),
}

impl From<PackWriteError> for RpcError {
    fn from(error: PackWriteError) -> RpcError {
        match error {
            PackWriteError::Exists(message) => RpcError::new(code::CONFLICT, message),
            PackWriteError::Failed(message) => RpcError::new(code::INTERNAL_ERROR, message),
        }
    }
}

/// The steps from the repository root down to the pack of `slug`, for [`write_saved_pack`]. `collide_dir` comes from
/// the `.collide` pointer, which is repository content: one the board loader would not follow is refused. Each part is
/// its own step, so the symlink check sees every folder below the root.
pub fn repo_pack_steps(collide_dir: &str, slug: &str) -> Result<Vec<String>, String> {
    let pointer = collide_core::board::CollidePointer {
        dir: collide_dir.to_string(),
    };
    collide_core::board::check_pointer(&pointer).map_err(|error| format!("`.collide`: {error}"))?;
    let mut steps: Vec<String> = collide_dir.split('/').map(str::to_string).collect();
    if steps.iter().any(|part| part.is_empty() || part == ".") {
        return Err(format!(
            "`.collide`: `dir: {collide_dir}` is not a plain relative path: no empty or `.` part, no trailing `/`"
        ));
    }
    steps.extend(["packs".to_string(), slug.to_string()]);
    Ok(steps)
}

/// Writes the files of [`to_pack_files`] into `base` joined with `steps`. A pack already there is replaced only when
/// `replace` says so and a save wrote it. No folder below `base` may be a symlink, so a repository cannot have a save
/// write outside itself. `pack.yaml` is written last, so a half-written pack is not read as one, and the old prompts it
/// no longer names are removed only after that, so a replace that stops partway leaves every prompt the old one names.
pub fn write_saved_pack(
    base: &Path,
    steps: &[String],
    files: &[(String, String)],
    replace: bool,
) -> Result<(), PackWriteError> {
    let failed = |path: &Path, error: std::io::Error| {
        PackWriteError::Failed(format!("{}: {error}", path.display()))
    };
    let real_folder = |path: &Path| match fs::symlink_metadata(path) {
        Ok(found) if !found.is_dir() => Err(PackWriteError::Failed(format!(
            "{} is not a folder (a symlink is not followed)",
            path.display()
        ))),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failed(path, error)),
    };
    let mut dir = base.to_path_buf();
    for step in steps {
        dir.push(step);
        real_folder(&dir)?;
    }
    let prompts = dir.join("prompts");
    real_folder(&prompts)?;
    match fs::read_to_string(dir.join("pack.yaml")) {
        Ok(found) if !found.starts_with(&format!("# {SAVED_PACK_HEADER}")) => {
            return Err(PackWriteError::Exists(format!(
                "{} holds a pack that no save wrote; choose another name",
                dir.display()
            )));
        }
        Ok(_) if !replace => {
            return Err(PackWriteError::Exists(format!(
                "a workflow is already saved in {}; save it with `replace` to replace it",
                dir.display()
            )));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(failed(&dir.join("pack.yaml"), error)),
    }
    fs::create_dir_all(&prompts).map_err(|error| failed(&prompts, error))?;
    for (path, text) in files.iter().rev() {
        let target = dir.join(path);
        let (parent, name) = (
            target.parent().unwrap_or(&dir),
            target.file_name().and_then(|n| n.to_str()).unwrap_or(path),
        );
        write_atomically(parent, name, text.as_bytes(), 0o644, |file| file)
            .map_err(|error| PackWriteError::Failed(error.to_string()))?;
    }
    // The prompts of steps the new workflow no longer has go with the old pack.
    for entry in fs::read_dir(&prompts).map_err(|error| failed(&prompts, error))? {
        let entry = entry.map_err(|error| failed(&prompts, error))?;
        let path = entry.path();
        if files.iter().any(|(file, _)| dir.join(file) == path) {
            continue;
        }
        let kind = entry.file_type().map_err(|error| failed(&path, error))?;
        let removed = if kind.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        removed.map_err(|error| failed(&path, error))?;
    }
    Ok(())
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

    /// The pack as the loader reads it: `pack.yaml` parsed and passed through the manifest check.
    fn manifest(files: &[(String, String)]) -> collide_core::pack::PackManifest {
        assert_eq!(files[0].0, "pack.yaml");
        let manifest: collide_core::pack::PackManifest =
            collide_core::yaml::load_yaml(files[0].1.as_bytes(), "pack.yaml").expect("loads");
        collide_core::pack_check::check_manifest(&manifest).expect("checks");
        manifest
    }

    #[test]
    fn saved_pack_loads_with_params_and_a_prompt_for_each_step_and_no_grants() {
        let wf = RequestWorkflow {
            name: "Ship Feature!".into(),
            steps: vec![
                RequestStep {
                    name: "Build Task".into(),
                    model_alias: "fast".into(),
                    instruction: "Implement {{feature}}".into(),
                    extra: BTreeMap::new(),
                },
                RequestStep {
                    name: "Check".into(),
                    model_alias: "strong".into(),
                    instruction: "Check {{feature}}".into(),
                    extra: BTreeMap::new(),
                },
            ],
            params: vec!["feature".into()],
            last_outcome: Some("ended done ($0.40)".into()),
            grants: vec!["push:github.com".into()],
        };
        let files =
            to_pack_files(&to_saved_template(&wf, "Ship Feature!"), "ship-feature").unwrap();
        assert!(
            files
                .iter()
                .all(|(_, text)| !text.contains("push:github.com"))
        );
        assert_eq!(
            files[1],
            (
                "prompts/build-task.md".to_string(),
                "Implement {{feature}}\n".to_string()
            )
        );
        let manifest = manifest(&files);
        assert_eq!(manifest.name, "ship-feature");
        assert_eq!(manifest.roles["check"].model.as_deref(), Some("strong"));
        let workflow = &manifest.workflows["ship-feature"];
        assert_eq!(workflow.params, vec!["feature"]);
        assert_eq!(workflow.start_phase(), Some("build-task"));
        assert!(workflow.external.is_empty());
    }

    #[test]
    fn saved_pack_keeps_hostile_text_out_of_the_manifest_and_phase_names_unique() {
        let step = |name: &str| RequestStep {
            name: name.into(),
            model_alias: "fast\rexternal: [x]".into(),
            instruction: "go".into(),
            extra: BTreeMap::new(),
        };
        let files = to_pack_files(
            &RequestWorkflow {
                name: "a".into(),
                steps: vec![step("Build"), step("build"), step("../../x"), step("end")],
                params: vec![],
                last_outcome: None,
                grants: vec![],
            },
            "a",
        )
        .unwrap();
        let paths: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "pack.yaml",
                "prompts/build.md",
                "prompts/build-2.md",
                "prompts/x.md",
                "prompts/end-4.md"
            ]
        );
        let workflow = &manifest(&files).workflows["a"];
        assert!(workflow.external.is_empty());
        assert_eq!(workflow.phases.iter().count(), 4);
    }

    #[test]
    fn only_a_saved_pack_is_replaced_and_only_when_asked() {
        let scratch = std::env::temp_dir().join(format!("collide-replace-{}", std::process::id()));
        let steps = ["a".to_string()];
        let files = |prompt: &str| {
            [
                (
                    "pack.yaml".to_string(),
                    format!("# {SAVED_PACK_HEADER}\nname: a\n"),
                ),
                (format!("prompts/{prompt}.md"), "go\n".to_string()),
            ]
        };
        write_saved_pack(&scratch, &steps, &files("old"), false).unwrap();
        assert!(matches!(
            write_saved_pack(&scratch, &steps, &files("new"), false),
            Err(PackWriteError::Exists(_))
        ));
        write_saved_pack(&scratch, &steps, &files("new"), true).unwrap();
        assert!(!scratch.join("a/prompts/old.md").exists());
        assert!(scratch.join("a/prompts/new.md").exists());

        fs::write(scratch.join("a/pack.yaml"), "name: a\n").unwrap();
        assert!(write_saved_pack(&scratch, &steps, &files("new"), true).is_err());
        fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn a_replace_that_stops_partway_keeps_every_prompt_of_the_old_pack() {
        let scratch = std::env::temp_dir().join(format!("collide-partway-{}", std::process::id()));
        let _ = fs::remove_dir_all(&scratch);
        let steps = ["a".to_string()];
        let manifest = format!("# {SAVED_PACK_HEADER}\nname: a\n");
        let files = |prompts: &[&str], manifest: &str| {
            let mut files = vec![("pack.yaml".to_string(), manifest.to_string())];
            for prompt in prompts {
                files.push((format!("prompts/{prompt}.md"), "go\n".to_string()));
            }
            files
        };
        write_saved_pack(&scratch, &steps, &files(&["one", "two"], &manifest), false).unwrap();
        // A folder where a new prompt goes stops the write after the other new prompt.
        fs::create_dir_all(scratch.join("a/prompts/blocked.md/full")).unwrap();
        let new = files(&["blocked", "three"], "new\n");
        assert!(write_saved_pack(&scratch, &steps, &new, true).is_err());
        assert_eq!(
            fs::read_to_string(scratch.join("a/pack.yaml")).unwrap(),
            manifest
        );
        assert!(scratch.join("a/prompts/one.md").is_file());
        assert!(scratch.join("a/prompts/two.md").is_file());
        fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn a_pack_cannot_take_the_name_of_the_built_in_pack_or_of_collides_settings() {
        for slug in ["collide", "agents", "disk"] {
            assert!(check_slug_free(slug).is_err(), "{slug}");
        }
        assert!(check_slug_free("ship-feature").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_collide_pointer_cannot_send_a_repo_save_outside_the_repository() {
        let scratch = std::env::temp_dir().join(format!("collide-pointer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&scratch);
        let (root, outside) = (scratch.join("repo"), scratch.join("outside"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(outside.join("sub")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let files = vec![("pack.yaml".to_string(), "name: ship\n".to_string())];
        let save = |dir: &str| {
            let steps = repo_pack_steps(dir, "ship")?;
            write_saved_pack(&root, &steps, &files, false).map_err(|error| format!("{error:?}"))
        };
        let absolute = outside.to_str().unwrap();
        for dir in ["../outside", absolute, "link/sub", "a//b", "./a", "a/"] {
            assert!(save(dir).is_err(), "{dir}");
            assert!(!outside.join("packs").exists(), "{dir}");
            assert!(!outside.join("sub/packs").exists(), "{dir}");
            assert!(!root.join("a").exists(), "{dir}");
        }
        save("config/collide").unwrap();
        assert!(root.join("config/collide/packs/ship/pack.yaml").is_file());
        fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn a_save_does_not_follow_a_symlink_out_of_the_repository() {
        let scratch = std::env::temp_dir().join(format!("collide-save-{}", std::process::id()));
        let (repo, outside) = (scratch.join("repo"), scratch.join("outside"));
        fs::create_dir_all(repo.join(".collide")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, repo.join(".collide/packs")).unwrap();
        let files = [("pack.yaml".to_string(), "name: a\n".to_string())];
        let steps = [".collide", "packs", "a"].map(String::from);
        assert!(write_saved_pack(&repo, &steps, &files, true).is_err());
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn another_name_with_the_same_slug_conflicts_and_the_same_name_does_not() {
        assert_eq!(slug_conflict(["Ship it"], "ship-it"), Some("Ship it"));
        assert_eq!(slug_conflict(["Ship it"], "Ship it"), None);
        assert_eq!(slug_conflict(["Ship it"], "Ship that"), None);
    }
}
