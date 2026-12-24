//! Tests for the `env:` templates (ts-0356-kf, 0.5 Env): one per rule. The order against the adapter's strip is in
//! the host's `env_order.rs`.

use collide_core::env_template::{TemplateError, TemplateValues, layered_env, render};
use collide_core::provider::TemplateFieldDecl;
use std::collections::BTreeMap;

fn map(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn declared(pattern: &str) -> Vec<TemplateFieldDecl> {
    vec![TemplateFieldDecl {
        name: "labelId".into(),
        pattern: pattern.into(),
    }]
}

fn render_field(value: &str, pattern: &str) -> Result<String, TemplateError> {
    let fields = map(&[("labelId", value)]);
    let declared = declared(pattern);
    let values = TemplateValues {
        task_fields: Some(&fields),
        declared_fields: &declared,
        ..Default::default()
    };
    render("{{ task.labelId }}", &values)
}

#[test]
fn a_phases_value_wins_over_its_roles() {
    let env = layered_env(
        &map(&[("COLLIDE_X", "x")]),
        &map(&[("A", "role"), ("B", "role")]),
        &map(&[("A", "phase")]),
        &TemplateValues::default(),
    )
    .unwrap();
    assert_eq!(
        env,
        map(&[("COLLIDE_X", "x"), ("A", "phase"), ("B", "role")])
    );
}

#[test]
fn template_fields_phase_dir_and_model_name_are_filled_in() {
    let fields = map(&[("labelId", "t01-042")]);
    let declared = declared(r"^t\d{2}-\d{3}$");
    let values = TemplateValues {
        phase_dir: Some("/runs/r 1/build"),
        model: Some("fast"),
        model_name: Some("sonnet"),
        model_name_pattern: Some("^[a-z]+$"),
        task_fields: Some(&fields),
        declared_fields: &declared,
        ..Default::default()
    };
    assert_eq!(
        render(
            "{{ task.labelId }}-{{model.name}}:{{ phase.dir }}/t",
            &values
        )
        .unwrap(),
        "t01-042-sonnet:/runs/r 1/build/t"
    );
}

#[test]
fn a_template_cannot_name_anything_else() {
    for name in ["task", "task_title", "config.token", "env.HOME"] {
        let error = render(&format!("{{{{ {name} }}}}"), &TemplateValues::default()).unwrap_err();
        assert_eq!(error, TemplateError::UnknownName { name: name.into() });
    }
}

#[test]
fn a_tag_that_is_not_a_closed_expression_is_refused() {
    for template in ["{% if x %}", "{# note #}", "{{ round"] {
        assert!(
            matches!(
                render(template, &TemplateValues::default()),
                Err(TemplateError::Syntax { .. })
            ),
            "{template}"
        );
    }
}

#[test]
fn a_run_of_several_tasks_has_no_task_fields() {
    let declared = declared(".*");
    let values = TemplateValues {
        declared_fields: &declared,
        ..Default::default()
    };
    assert!(matches!(
        render("{{ task.labelId }}", &values),
        Err(TemplateError::Unavailable { .. })
    ));
}

#[test]
fn a_field_the_provider_did_not_declare_is_refused() {
    let fields = map(&[("title", "rm")]);
    let values = TemplateValues {
        task_fields: Some(&fields),
        ..Default::default()
    };
    assert!(matches!(
        render("{{ task.title }}", &values),
        Err(TemplateError::UndeclaredField { .. })
    ));
}

#[test]
fn the_safe_token_refuses_dot_dot_a_leading_dash_and_a_leading_dot() {
    for value in ["a..b", "-rf", ".hidden"] {
        assert!(
            matches!(render_field(value, ".*"), Err(TemplateError::Unsafe { .. })),
            "{value}"
        );
    }
}

#[test]
fn a_value_that_fails_its_providers_pattern_is_refused() {
    assert!(matches!(
        render_field("T-01-042", r"^t\d{2}-\d{3}$"),
        Err(TemplateError::FieldPattern { .. })
    ));
}

#[test]
fn a_model_name_that_fails_the_packs_pattern_is_refused() {
    let values = TemplateValues {
        model_name: Some("sonnet-4"),
        model_name_pattern: Some("^[a-z]+$"),
        ..Default::default()
    };
    assert!(matches!(
        render("{{ model.name }}", &values),
        Err(TemplateError::Model(_))
    ));
}
