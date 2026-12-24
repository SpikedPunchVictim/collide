//! Tests for loading the rest of `pack.yaml` (ts-0350-aq): each key over the fixture packs with its namespaced name in
//! the pack review, a name declared twice, each YAML hazard with its line, and task text in a template.

use collide_core::pack::PackManifest;
use collide_core::pack_check::{ManifestError, check_manifest};
use collide_core::trust::{PackReview, pack_review};
use collide_core::yaml::{load_yaml, load_yaml_file};
use std::path::Path;

/// The manifests of the fixture packs. A fixture that is broken on purpose is left out.
fn fixtures() -> Vec<PackManifest> {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/packs");
    std::fs::read_dir(packs)
        .unwrap()
        .filter_map(|entry| load_yaml_file(&entry.unwrap().path().join("pack.yaml")).ok())
        .filter(|manifest| check_manifest(manifest).is_ok())
        .collect()
}

fn load(body: &str) -> Result<PackManifest, String> {
    let text = format!("apiVersion: collide/v0\nname: demo\n{body}");
    load_yaml(text.as_bytes(), "pack.yaml").map_err(|error| error.to_string())
}

/// Every fixture pack's review declares each `line` of that pack, and at least one fixture has such a line.
fn assert_declares(line: impl Fn(&PackManifest, &str) -> Vec<String>) {
    let mut checked = 0;
    for manifest in fixtures() {
        let review: PackReview = pack_review(&manifest);
        let shown = review.render("repo:x", None);
        for line in line(&manifest, &manifest.name) {
            assert!(review.declares.contains(&line), "{line}: {review:?}");
            assert!(shown.contains(&format!("  {line}\n")), "{shown}");
            checked += 1;
        }
    }
    assert!(checked > 0, "no fixture pack has this key");
}

fn named<V>(
    kind: &str,
    pack: &str,
    entries: &std::collections::BTreeMap<String, V>,
) -> Vec<String> {
    entries
        .keys()
        .map(|name| format!("{kind} {pack}/{name}"))
        .collect()
}

#[test]
fn roles_are_loaded_and_shown_namespaced() {
    assert_declares(|m, pack| named("role", pack, &m.roles));
}

#[test]
fn prompts_are_loaded_and_shown_namespaced() {
    assert_declares(|m, pack| named("prompt", pack, &m.prompts));
}

#[test]
fn gates_are_loaded_and_shown_namespaced() {
    assert_declares(|m, pack| named("gate", pack, &m.gates));
}

#[test]
fn launch_parameters_are_loaded_and_shown_namespaced() {
    assert_declares(|m, pack| named("launch parameter", pack, &m.launch));
}

#[test]
fn workspaces_are_loaded_and_shown_namespaced() {
    assert_declares(|m, pack| named("workspace", pack, &m.workspaces));
}

#[test]
fn integrations_are_loaded_and_shown_namespaced() {
    assert_declares(|m, pack| named("integration", pack, &m.integrations));
}

#[test]
fn record_is_loaded_and_shown_with_its_paths() {
    assert_declares(|m, pack| {
        m.record
            .iter()
            .map(|record| format!("{pack} records: {}", record.paths.join(", ")))
            .collect()
    });
}

#[test]
fn protected_paths_are_loaded_and_shown_with_their_effect() {
    let manifest = load("protectedPaths: { paths: [\"a/**\", b], at: phase-end }\n").unwrap();
    assert_eq!(
        pack_review(&manifest).declares,
        ["demo protects (fails the phase): a/**, b"]
    );
    let manifest = load("protectedPaths: [c]\n").unwrap();
    assert_eq!(
        pack_review(&manifest).declares,
        ["demo protects (flagged in review): c"]
    );
}

#[test]
fn metrics_and_experiment_are_checked_and_declare_nothing() {
    let manifest =
        load("metrics: { import: { script: m.sh } }\nexperiment: { branchPrefix: x/ }\n").unwrap();
    check_manifest(&manifest).unwrap();
    assert!(pack_review(&manifest).declares.is_empty());

    let bad = load("metrics: { import: { script: ../m.sh } }\n").unwrap();
    assert!(check_manifest(&bad).is_err());
    let unknown = load("experiment:\n  arms: 2\n").unwrap_err();
    assert!(unknown.contains("arms"), "{unknown}");
}

#[test]
fn a_name_declared_twice_in_one_namespace_is_refused_at_its_line() {
    for (key, value) in [
        ("roles", "{ agent: claude }"),
        ("prompts", "p.md"),
        ("gates", "{ script: g.sh }"),
        ("launch", "{ type: string }"),
        ("workspaces", "{ create: { script: c.sh } }"),
        ("integrations", "{ script: i.sh }"),
    ] {
        let error = load(&format!("{key}:\n  a: {value}\n  a: {value}\n")).unwrap_err();
        assert!(
            error.contains("duplicate") && error.contains("pack.yaml:5"),
            "{key}: {error}"
        );
    }
}

// The hazards. `body` starts on line 3.

#[test]
fn no_and_on_are_strings_where_the_schema_wants_a_string() {
    let manifest = load("prompts:\n  no: on\n").unwrap();
    assert_eq!(manifest.prompts["no"], "on");
}

#[test]
fn no_where_the_schema_wants_a_boolean_is_refused_at_its_line() {
    let error = load("roles:\n  a: { agent: claude, readOnly: no }\n").unwrap_err();
    assert!(error.contains("pack.yaml:4"), "{error}");
}

#[test]
fn on_as_an_unknown_key_is_refused_at_its_line() {
    let error = load("on: push\n").unwrap_err();
    assert!(error.contains("pack.yaml:3"), "{error}");
}

#[test]
fn a_bare_version_number_is_refused_at_its_line() {
    let error = load("version: 1.10\n").unwrap_err();
    assert!(error.contains("pack.yaml:3"), "{error}");
}

#[test]
fn a_duplicate_key_is_refused_at_its_line() {
    let error = load("version: \"1\"\nversion: \"2\"\n").unwrap_err();
    assert!(error.contains("pack.yaml:4"), "{error}");
}

fn task_text(body: &str) -> bool {
    check_manifest(&load(body).unwrap())
        .err()
        .is_some_and(|errors| {
            errors
                .iter()
                .any(|error| matches!(error, ManifestError::TaskText { .. }))
        })
}

#[test]
fn an_environment_template_with_task_text_is_refused() {
    for template in [
        "{{ task.title }}",
        "x-{{task.body}}",
        "{{ task.labelId }}{{ task.title }}",
        "{{ task }}",
        "{{ task['title'] }}",
        "{{ task.labelId | default(task.title) }}",
        "{% if task.title %}a{% endif %}",
        "{{ task.title",
    ] {
        let yaml = serde_json::to_string(template).unwrap();
        let body = format!("roles:\n  a: {{ agent: claude, env: {{ A: {yaml} }} }}\n");
        assert!(task_text(&body), "{template}");
        assert!(
            task_text(&format!("experiment: {{ env: {{ A: {yaml} }} }}\n")),
            "{template}"
        );
    }
}

#[test]
fn a_phase_label_with_task_text_is_refused() {
    assert!(task_text(
        "workflows:\n  w:\n    phases:\n      p: { role: r, prompt: x, label: \"{{ task.title }}\" }\n"
    ));
}

#[test]
fn a_template_field_and_other_variables_are_allowed() {
    assert!(!task_text(
        "roles:\n  a: { agent: claude, env: { A: \"{{ task.labelId }}-{{ phase.label }} task.title\" } }\n"
    ));
}
