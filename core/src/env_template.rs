//! The `env:` templates of a role and a phase (0.5, Env). A template is text with `{{ name }}` tags, and `name` is one
//! of a fixed set, so no template can reach task text. Every value that did not come from Collide itself is checked
//! before it is put in.
//!
//! [`layered_env`] builds the variables a hook or a phase gets on top of its base environment. The adapter's variables
//! are stripped from that base first, by the host (`BaseEnvironment::for_child`), then these are added.

use crate::provider::TemplateFieldDecl;
use crate::resolve::{ResolveError, check_model_name, is_safe_token};
use regex::Regex;
use std::collections::BTreeMap;
use std::fmt;

/// What a template may be filled from. `None` means the value does not exist here (a workspace hook has no phase), and
/// a template that names it is refused.
#[derive(Debug, Clone, Default)]
pub struct TemplateValues<'a> {
    pub run_slug: Option<&'a str>,
    pub phase_label: Option<&'a str>,
    /// A path Collide made, so it is not held to the safe token.
    pub phase_dir: Option<&'a str>,
    pub round: Option<u32>,
    /// The model alias.
    pub model: Option<&'a str>,
    pub model_name: Option<&'a str>,
    /// The pack's `requires.modelName`.
    pub model_name_pattern: Option<&'a str>,
    /// A fan-out instance's label.
    pub instance: Option<&'a str>,
    /// The template fields of the run's task. `None` unless the run has exactly one task.
    pub task_fields: Option<&'a BTreeMap<String, String>>,
    /// The template fields the task's provider declared, with their patterns.
    pub declared_fields: &'a [TemplateFieldDecl],
}

/// Why a template was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    /// Anything but a closed `{{ name }}`.
    Syntax { tag: String },
    /// A name no template may use.
    UnknownName { name: String },
    /// A name that may be used, but has no value here.
    Unavailable { name: String },
    /// A `task.<field>` the provider did not declare.
    UndeclaredField { field: String },
    /// A value that is not a safe token (0.5).
    Unsafe { name: String, value: String },
    /// A field's value that fails its provider's pattern, or a pattern that is not a regular expression.
    FieldPattern {
        field: String,
        value: String,
        pattern: String,
    },
    /// A `model.name` that is refused.
    Model(ResolveError),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { tag } => {
                write!(f, "`{tag}`: a template may hold only `{{{{ name }}}}` tags")
            }
            Self::UnknownName { name } => write!(f, "a template cannot use `{name}`"),
            Self::Unavailable { name } => write!(f, "`{name}` has no value here"),
            Self::UndeclaredField { field } => {
                write!(f, "the provider declares no template field `{field}`")
            }
            Self::Unsafe { name, value } => {
                write!(f, "the value `{value}` of `{name}` is not a safe token")
            }
            Self::FieldPattern {
                field,
                value,
                pattern,
            } => write!(
                f,
                "the value `{value}` of `task.{field}` does not match the provider's pattern `{pattern}`"
            ),
            Self::Model(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for TemplateError {}

/// A [`TemplateError`] and the variable whose template it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvError {
    pub variable: String,
    pub error: TemplateError,
}

impl fmt::Display for EnvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "env `{}`: {}", self.variable, self.error)
    }
}

impl std::error::Error for EnvError {}

/// `collide` (the `COLLIDE_*` variables), then the role's templates, then the phase's, each winning over the one
/// before. Only the templates are rendered. A role's value that the phase replaces is still checked.
pub fn layered_env(
    collide: &BTreeMap<String, String>,
    role: &BTreeMap<String, String>,
    phase: &BTreeMap<String, String>,
    values: &TemplateValues,
) -> Result<BTreeMap<String, String>, EnvError> {
    let mut env = collide.clone();
    for (variable, template) in role.iter().chain(phase) {
        let value = render(template, values).map_err(|error| EnvError {
            variable: variable.clone(),
            error,
        })?;
        env.insert(variable.clone(), value);
    }
    Ok(env)
}

/// Fills `template`. What is put in is never read again as a template.
pub fn render(template: &str, values: &TemplateValues) -> Result<String, TemplateError> {
    render_with(template, |name| value_of(name, values))
}

/// The `{{ name }}` syntax alone: `value` says what a name stands for, or refuses it.
pub(crate) fn render_with(
    template: &str,
    value: impl Fn(&str) -> Result<String, TemplateError>,
) -> Result<String, TemplateError> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = ["{{", "{%", "{#"]
        .iter()
        .filter_map(|open| rest.find(open))
        .min()
    {
        let tag = &rest[start..];
        let syntax = || TemplateError::Syntax {
            tag: tag.to_string(),
        };
        let body = tag.strip_prefix("{{").ok_or_else(syntax)?;
        let end = body.find("}}").ok_or_else(syntax)?;
        out.push_str(&rest[..start]);
        out.push_str(&value(body[..end].trim())?);
        rest = &body[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

fn value_of(name: &str, values: &TemplateValues) -> Result<String, TemplateError> {
    let unavailable = || TemplateError::Unavailable {
        name: name.to_string(),
    };
    let token = |value: Option<&str>| {
        let value = value.ok_or_else(unavailable)?;
        if is_safe_token(value) {
            Ok(value.to_string())
        } else {
            Err(TemplateError::Unsafe {
                name: name.to_string(),
                value: value.to_string(),
            })
        }
    };
    match name {
        "run.slug" => token(values.run_slug),
        "phase.label" => token(values.phase_label),
        "phase.dir" => values.phase_dir.map(str::to_string).ok_or_else(unavailable),
        "round" => values
            .round
            .map(|round| round.to_string())
            .ok_or_else(unavailable),
        "model" => token(values.model),
        "model.name" => {
            let model_name = values.model_name.ok_or_else(unavailable)?;
            check_model_name(
                values.model.unwrap_or_default(),
                model_name,
                values.model_name_pattern,
            )
            .map_err(TemplateError::Model)?;
            Ok(model_name.to_string())
        }
        "instance" => token(values.instance),
        _ => {
            let field = name
                .strip_prefix("task.")
                .ok_or_else(|| TemplateError::UnknownName {
                    name: name.to_string(),
                })?;
            let declared = values
                .declared_fields
                .iter()
                .find(|declared| declared.name == field)
                .ok_or_else(|| TemplateError::UndeclaredField {
                    field: field.to_string(),
                })?;
            let value = token(
                values
                    .task_fields
                    .and_then(|fields| fields.get(field))
                    .map(String::as_str),
            )?;
            if Regex::new(&declared.pattern).is_ok_and(|regex| regex.is_match(&value)) {
                Ok(value)
            } else {
                Err(TemplateError::FieldPattern {
                    field: field.to_string(),
                    value,
                    pattern: declared.pattern.clone(),
                })
            }
        }
    }
}
