//! Predicted file-overlap parallel scheduler and standardized role model tiering (ts-0325-ux).
//!
//! Pure sans-IO scheduling rules for `Up next` / Autopilot:
//! - Overlaps ready tasks up to `max_concurrency` when their predicted touched paths/modules are disjoint.
//! - Serializes tasks predicted to edit overlapping files or directories (or with unknown empty touch sets).
//! - Standardizes fast / balanced / frontier model tiers per workflow role.

use crate::agent::ModelRef;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Standardized model tiers for workflow roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelTier {
    /// Mechanical triage, adjudication deduplication, acceptance verification, preflight checks.
    Fast,
    /// Standard implementation / builder phases.
    Balanced,
    /// Deep architectural review and complex fixes.
    Frontier,
}

impl ModelTier {
    /// Default model alias key looked up in the user's `models.yaml`.
    pub fn default_alias(self) -> &'static str {
        match self {
            ModelTier::Fast => "fast",
            ModelTier::Balanced => "balanced",
            ModelTier::Frontier => "strong",
        }
    }
}

/// Chooses the default [`ModelTier`] for a role name (`pack/role` or plain `role`).
pub fn default_tier_for_role(role_name: &str) -> ModelTier {
    let local = role_name
        .rsplit_once('/')
        .map(|(_, r)| r)
        .unwrap_or(role_name)
        .to_ascii_lowercase();
    match local.as_str() {
        "triage" | "adjudicate" | "adjudicator" | "acceptance" | "preflight" | "check" => {
            ModelTier::Fast
        }
        "reviewer" | "review" | "architect" | "auditor" => ModelTier::Frontier,
        _ => ModelTier::Balanced,
    }
}

/// Resolves a role's model alias through a profile override map and the user's `models` table, falling back cleanly
/// from `balanced` to `fast` or `strong` when only two aliases are configured.
pub fn resolve_tiered_model(
    role_name: &str,
    explicit_alias: Option<&str>,
    profile_models: &BTreeMap<String, String>,
    user_models: &BTreeMap<String, ModelRef>,
) -> Option<ModelRef> {
    let alias = explicit_alias
        .map(str::to_string)
        .or_else(|| profile_models.get(role_name).cloned())
        .unwrap_or_else(|| default_tier_for_role(role_name).default_alias().to_string());

    if let Some(found) = user_models.get(&alias) {
        return Some(found.clone());
    }
    if alias == "balanced" {
        return user_models
            .get("fast")
            .or_else(|| user_models.get("strong"))
            .cloned();
    }
    None
}

/// Candidate or active task with predicted touched files/directories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub key: String,
    /// Predicted relative file or directory paths touched by this task (e.g. `core/src/engine.rs`, `app/src/runs/`).
    /// An empty list means unknown scope and is conservatively treated as overlapping everything.
    pub predicted_paths: Vec<String>,
    /// Open task keys that must complete before this task starts.
    #[serde(default)]
    pub open_blockers: Vec<String>,
}

fn normalize_path(path: &str) -> String {
    let trimmed = path.trim().trim_start_matches("./").trim_end_matches('/');
    trimmed.to_string()
}

fn single_path_overlaps(a: &str, b: &str) -> bool {
    let na = normalize_path(a);
    let nb = normalize_path(b);
    if na.is_empty() || nb.is_empty() {
        return true;
    }
    if na == nb {
        return true;
    }
    // Directory prefix containment: `core/src` overlaps `core/src/engine.rs`.
    nb.strip_prefix(&na).is_some_and(|r| r.starts_with('/'))
        || na.strip_prefix(&nb).is_some_and(|r| r.starts_with('/'))
}

/// True when two tasks' predicted touch sets overlap (or when either touch set is empty/unknown).
pub fn touch_sets_overlap(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return true;
    }
    for pa in a {
        for pb in b {
            if single_path_overlaps(pa, pb) {
                return true;
            }
        }
    }
    false
}

/// Selects the next wave of ready tasks to launch concurrently without exceeding `max_concurrency` and without
/// overlapping predicted file/module touch sets against active runs or other tasks in the same wave.
pub fn schedule_next_wave(
    ready_queue: &[ScheduledTask],
    active: &[ScheduledTask],
    max_concurrency: usize,
) -> Vec<String> {
    if max_concurrency == 0 || active.len() >= max_concurrency {
        return Vec::new();
    }
    let slots = max_concurrency - active.len();
    let mut chosen: Vec<&ScheduledTask> = Vec::new();
    let mut chosen_keys: Vec<String> = Vec::new();

    for candidate in ready_queue {
        if chosen.len() >= slots {
            break;
        }
        if !candidate.open_blockers.is_empty() {
            continue;
        }
        let conflicts_active = active
            .iter()
            .any(|run| touch_sets_overlap(&candidate.predicted_paths, &run.predicted_paths));
        if conflicts_active {
            continue;
        }
        let conflicts_chosen = chosen
            .iter()
            .any(|other| touch_sets_overlap(&candidate.predicted_paths, &other.predicted_paths));
        if conflicts_chosen {
            continue;
        }
        chosen.push(candidate);
        chosen_keys.push(candidate.key.clone());
    }

    chosen_keys
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(key: &str, paths: &[&str]) -> ScheduledTask {
        ScheduledTask {
            key: key.to_string(),
            predicted_paths: paths.iter().map(|s| s.to_string()).collect(),
            open_blockers: Vec::new(),
        }
    }

    #[test]
    fn overlaps_disjoint_tasks_and_serializes_conflicting_or_unknown_tasks() {
        let active = vec![task("t-active", &["core/src/engine.rs"])];
        let queue = vec![
            // Overlaps active via exact file.
            task("t-conflict-file", &["core/src/engine.rs"]),
            // Overlaps active via parent directory.
            task("t-conflict-dir", &["core/src/"]),
            // Disjoint frontend task -> can launch!
            task("t-app", &["app/src/runs/TracksPage.tsx"]),
            // Overlaps t-app -> serialized!
            task("t-app-2", &["app/src/runs/"]),
            // Disjoint docs task -> can launch alongside t-app!
            task("t-docs", &["docs/guide.md"]),
            // Unknown touch set -> conservatively serialized!
            task("t-unknown", &[]),
        ];

        let wave = schedule_next_wave(&queue, &active, 4);
        assert_eq!(wave, ["t-app", "t-docs"]);

        // Concurrency cap of 2 with 1 active admits only 1 new task.
        let capped = schedule_next_wave(&queue, &active, 2);
        assert_eq!(capped, ["t-app"]);

        // Unknown touch set CAN run alone when nothing else is active.
        let solo = schedule_next_wave(&[task("t-unknown", &[])], &[], 2);
        assert_eq!(solo, ["t-unknown"]);
    }

    #[test]
    fn resolves_standardized_model_tiers_for_roles() {
        assert_eq!(
            default_tier_for_role("collide/adjudicator"),
            ModelTier::Fast
        );
        assert_eq!(default_tier_for_role("collide/acceptance"), ModelTier::Fast);
        assert_eq!(
            default_tier_for_role("collide/builder"),
            ModelTier::Balanced
        );
        assert_eq!(
            default_tier_for_role("collide/reviewer"),
            ModelTier::Frontier
        );

        let user_models = BTreeMap::from([
            (
                "fast".to_string(),
                ModelRef {
                    id: Some("claude-haiku".into()),
                    name: "claude-haiku".into(),
                },
            ),
            (
                "strong".to_string(),
                ModelRef {
                    id: Some("claude-opus".into()),
                    name: "claude-opus".into(),
                },
            ),
        ]);
        let adj = resolve_tiered_model("collide/adjudicator", None, &BTreeMap::new(), &user_models)
            .unwrap();
        assert_eq!(adj.name, "claude-haiku");

        let rev =
            resolve_tiered_model("collide/reviewer", None, &BTreeMap::new(), &user_models).unwrap();
        assert_eq!(rev.name, "claude-opus");

        // Balanced falls back cleanly to fast when only fast/strong are defined.
        let bld =
            resolve_tiered_model("collide/builder", None, &BTreeMap::new(), &user_models).unwrap();
        assert_eq!(bld.name, "claude-haiku");
    }
}
