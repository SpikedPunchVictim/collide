//! Resolution of the names a workflow and a role use into the things a run will start (0.3, Who picks what; 0.4,
//! Implementations, chosen per workflow). Two kinds, one filled and one an outline:
//!
//! | what | function | filled by |
//! |---|---|---|
//! | a role's model alias, per user | [`resolve_model_alias`] | Stage 3b (filled) |
//! | a workflow's `workspace` and `integrate` | [`resolve_implementations`] | Stage 7 |
//!
//! Both are pure: they read parsed values and return a result or a refusal that names what failed.

use crate::agent::ModelRef;
use crate::pack::PackManifest;
use crate::workflow::Workflow;
use regex::Regex;
use std::collections::BTreeMap;
use std::fmt;

/// A named implementation a run will use for one step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImplementationRef {
    /// The one Collide ships: for a workspace, `git worktree add` (0.4).
    Builtin,
    /// `pack/name`, as a pack's manifest declares it under `workspaces:`, `integrations:` or `syncs:`.
    Pack { pack: String, name: String },
}

/// The implementations a run resolved at launch, which the run records and the preview names (0.4, 0.8). A workflow
/// that names no workspace uses the built-in one. A workflow that names no `integrate` has none, so it cannot be
/// accepted, and review says why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedImplementations {
    pub workspace: ImplementationRef,
    pub integrate: Option<ImplementationRef>,
}

/// Why a name did not resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    /// The alias has no mapping for this tool in the user's `models.yaml`.
    UnmappedAlias { alias: String },
    /// The mapped `model.name` is not a safe token (0.5), so it cannot reach env values, paths or arguments.
    UnsafeModelName { alias: String, name: String },
    /// The pack's `requires.modelName` is not a regular expression.
    InvalidModelNamePattern { pattern: String, message: String },
    /// The mapped `model.name` fails the pack's `requires.modelName` pattern.
    ModelNameFailsPattern {
        alias: String,
        name: String,
        pattern: String,
    },
    /// A workflow names an implementation that no loaded pack declares.
    UnknownImplementation { workflow: String, name: String },
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResolveError::UnmappedAlias { alias } => write!(
                f,
                "the model alias `{alias}` has no mapping in models.yaml for this tool"
            ),
            ResolveError::UnsafeModelName { alias, name } => write!(
                f,
                "the model name {name:?} that alias `{alias}` maps to is not a safe token: use 1 to 64 characters from A-Z a-z 0-9 . _ -, not starting with `-` or `.`, and without `..` (an id that does not fit goes in `id`)"
            ),
            ResolveError::InvalidModelNamePattern { pattern, message } => write!(
                f,
                "the pack's `requires.modelName` pattern `{pattern}` is not a regular expression: {message}"
            ),
            ResolveError::ModelNameFailsPattern {
                alias,
                name,
                pattern,
            } => write!(
                f,
                "the model `{name}` that alias `{alias}` maps to does not match the pack's `requires.modelName` pattern `{pattern}`"
            ),
            ResolveError::UnknownImplementation { workflow, name } => write!(
                f,
                "workflow `{workflow}` names the implementation `{name}`, which no loaded pack declares"
            ),
        }
    }
}

impl std::error::Error for ResolveError {}

/// Whether `text` is a safe token (0.5): 1 to 64 characters from `[A-Za-z0-9._-]`, not starting with `-` or `.`, and
/// never containing `..`. A value that passes cannot become a flag, climb out of a directory or route text into a
/// template.
pub fn is_safe_token(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !text.starts_with(['-', '.'])
        && !text.contains("..")
}

/// Resolves a role's model alias (`fast`, `strong`) to the model of the tool's mapping (0.3, Who picks what). An alias
/// with no entry in `mapping` is refused with its name. A mapped `name` that is not a safe token is refused, then one
/// that fails `required_pattern` (the pack's `requires.modelName`, a regular expression) is refused with the pattern.
/// Only the `name` is checked: a mapping's `id` is opaque, passes through untouched and is in no refusal. The alias
/// never switches the tool: `mapping` is the one tool's.
pub fn resolve_model_alias(
    alias: &str,
    mapping: &BTreeMap<String, ModelRef>,
    required_pattern: Option<&str>,
) -> Result<ModelRef, ResolveError> {
    let model = mapping
        .get(alias)
        .ok_or_else(|| ResolveError::UnmappedAlias {
            alias: alias.to_string(),
        })?;
    check_model_name(alias, &model.name, required_pattern)?;
    Ok(model.clone())
}

/// Refuses a `model.name` that is not a safe token, then one that fails the pack's `requires.modelName`.
pub fn check_model_name(
    alias: &str,
    name: &str,
    required_pattern: Option<&str>,
) -> Result<(), ResolveError> {
    if !is_safe_token(name) {
        return Err(ResolveError::UnsafeModelName {
            alias: alias.to_string(),
            name: name.to_string(),
        });
    }
    if let Some(pattern) = required_pattern {
        let regex = Regex::new(pattern).map_err(|error| ResolveError::InvalidModelNamePattern {
            pattern: pattern.to_string(),
            message: error.to_string(),
        })?;
        if !regex.is_match(name) {
            return Err(ResolveError::ModelNameFailsPattern {
                alias: alias.to_string(),
                name: name.to_string(),
                pattern: pattern.to_string(),
            });
        }
    }
    Ok(())
}

/// Resolves the `workspace:` and `integrate:` of `workflow` (named `workflow_name` in messages) against the loaded packs (0.4). A name is `pack/name`
/// and must be declared by that pack; a workflow with no `workspace:` gets [`ImplementationRef::Builtin`]. An unknown
/// name is refused with the workflow's and the implementation's names.
pub fn resolve_implementations(
    workflow_name: &str,
    workflow: &Workflow,
    packs: &BTreeMap<String, PackManifest>,
) -> Result<ResolvedImplementations, ResolveError> {
    let workspace = match &workflow.workspace {
        None => ImplementationRef::Builtin,
        Some(spec) => {
            let (pack, name) = parse_impl_ref(workflow_name, spec)?;
            let declared = packs
                .get(pack)
                .is_some_and(|manifest| manifest.workspaces.contains_key(name));
            if !declared {
                return Err(ResolveError::UnknownImplementation {
                    workflow: workflow_name.to_string(),
                    name: spec.clone(),
                });
            }
            ImplementationRef::Pack {
                pack: pack.to_string(),
                name: name.to_string(),
            }
        }
    };
    let integrate = match &workflow.integrate {
        None => None,
        Some(spec) => {
            let (pack, name) = parse_impl_ref(workflow_name, spec)?;
            let declared = packs
                .get(pack)
                .is_some_and(|manifest| manifest.integrations.contains_key(name));
            if !declared {
                return Err(ResolveError::UnknownImplementation {
                    workflow: workflow_name.to_string(),
                    name: spec.clone(),
                });
            }
            Some(ImplementationRef::Pack {
                pack: pack.to_string(),
                name: name.to_string(),
            })
        }
    };
    Ok(ResolvedImplementations {
        workspace,
        integrate,
    })
}

fn parse_impl_ref<'a>(
    workflow_name: &str,
    spec: &'a str,
) -> Result<(&'a str, &'a str), ResolveError> {
    match spec.split_once('/') {
        Some((pack, name)) if !pack.is_empty() && !name.is_empty() && !name.contains('/') => {
            Ok((pack, name))
        }
        _ => Err(ResolveError::UnknownImplementation {
            workflow: workflow_name.to_string(),
            name: spec.to_string(),
        }),
    }
}
