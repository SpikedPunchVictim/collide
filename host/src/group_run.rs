//! Group runs (0.4; ts-0467-ym): starts several ready tasks in dependency order under a concurrency cap.
//!
//! A dependent task starts only once every dependency's `merged { commit }` is an ancestor of the target line's ref.
//! An open pull request or unmerged run does not count. State is plain serializable JSON so a daemon restart resumes
//! the group where it left off.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// One task requested as part of a group run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupTask {
    pub key: String,
    /// Must be `"ready"` to start in a group.
    pub status: String,
    /// Keys of tasks inside this group that must merge before this task starts.
    #[serde(default)]
    pub blocked_by: Vec<String>,
}

/// Errors returned while validating a group plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupError {
    Empty,
    InvalidCap,
    NotReady { task: String, status: String },
    Cycle { tasks: Vec<String> },
}

impl std::fmt::Display for GroupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GroupError::Empty => write!(f, "a group needs at least one task"),
            GroupError::InvalidCap => write!(f, "the concurrency cap must be at least 1"),
            GroupError::NotReady { task, status } => {
                write!(f, "task {task} is {status}; only ready tasks can start")
            }
            GroupError::Cycle { tasks } => {
                write!(f, "dependency cycle in group: {}", tasks.join(" -> "))
            }
        }
    }
}

/// Current status of one task inside a running group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum GroupItemState {
    Pending,
    Running { run: String },
    /// Completed and merged into the line at `commit`.
    Merged { commit: String },
    /// Ended without merging (e.g. an open PR, failed, or stopped): does not unblock dependents.
    Unmerged { reason: String },
}

/// Persistent state of a group run. Round-trips through JSON so a daemon restart resumes cleanly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupState {
    pub cap: usize,
    pub tasks: Vec<GroupTask>,
    /// Validated topological launch order.
    pub order: Vec<String>,
    pub states: BTreeMap<String, GroupItemState>,
}

impl GroupState {
    /// Validates readiness, cap, and acyclicity, and returns the initial pending group state.
    pub fn plan(tasks: Vec<GroupTask>, cap: usize) -> Result<Self, GroupError> {
        if tasks.is_empty() {
            return Err(GroupError::Empty);
        }
        if cap == 0 {
            return Err(GroupError::InvalidCap);
        }
        for task in &tasks {
            if task.status != "ready" {
                return Err(GroupError::NotReady {
                    task: task.key.clone(),
                    status: task.status.clone(),
                });
            }
        }

        let keys: BTreeSet<&str> = tasks.iter().map(|t| t.key.as_str()).collect();
        let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();

        for task in &tasks {
            indegree.entry(task.key.as_str()).or_insert(0);
            for dep in &task.blocked_by {
                if !keys.contains(dep.as_str()) {
                    continue;
                }
                *indegree.entry(task.key.as_str()).or_insert(0) += 1;
                dependents
                    .entry(dep.as_str())
                    .or_default()
                    .push(task.key.as_str());
            }
        }

        let mut queue: VecDeque<&str> = tasks
            .iter()
            .filter(|t| indegree.get(t.key.as_str()).copied().unwrap_or(0) == 0)
            .map(|t| t.key.as_str())
            .collect();
        let mut order: Vec<String> = Vec::with_capacity(tasks.len());

        while let Some(node) = queue.pop_front() {
            order.push(node.to_string());
            if let Some(nexts) = dependents.get(node) {
                for &next in nexts {
                    if let Some(count) = indegree.get_mut(next) {
                        *count = count.saturating_sub(1);
                        if *count == 0 {
                            queue.push_back(next);
                        }
                    }
                }
            }
        }

        if order.len() != tasks.len() {
            let stuck: Vec<String> = tasks
                .iter()
                .filter(|t| indegree.get(t.key.as_str()).copied().unwrap_or(0) > 0)
                .map(|t| t.key.clone())
                .collect();
            return Err(GroupError::Cycle { tasks: stuck });
        }

        let states = tasks
            .iter()
            .map(|t| (t.key.clone(), GroupItemState::Pending))
            .collect();
        Ok(Self {
            cap,
            tasks,
            order,
            states,
        })
    }

    /// Returns up to `cap - running` pending tasks whose in-group dependencies are all merged into the line's ref
    /// (`is_ancestor(commit)` is true).
    pub fn next_to_start(&self, is_ancestor: impl Fn(&str) -> bool) -> Vec<String> {
        let running = self
            .states
            .values()
            .filter(|s| matches!(s, GroupItemState::Running { .. }))
            .count();
        if running >= self.cap {
            return Vec::new();
        }
        let by_key: BTreeMap<&str, &GroupTask> =
            self.tasks.iter().map(|t| (t.key.as_str(), t)).collect();
        let mut ready = Vec::new();
        let slots = self.cap - running;
        for key in &self.order {
            if ready.len() >= slots {
                break;
            }
            if !matches!(self.states.get(key), Some(GroupItemState::Pending)) {
                continue;
            }
            let Some(task) = by_key.get(key.as_str()) else {
                continue;
            };
            let deps_merged = task.blocked_by.iter().all(|dep| {
                match self.states.get(dep) {
                    // Dependencies outside this group are ignored here; in-group ones require a merged ancestor commit.
                    None => true,
                    Some(GroupItemState::Merged { commit }) => is_ancestor(commit),
                    Some(_) => false,
                }
            });
            if deps_merged {
                ready.push(key.clone());
            }
        }
        ready
    }

    /// Marks `task` as started under `run`.
    pub fn mark_running(&mut self, task: &str, run: String) {
        if let Some(state) = self.states.get_mut(task) {
            *state = GroupItemState::Running { run };
        }
    }

    /// Marks `task` as merged at `commit`.
    pub fn mark_merged(&mut self, task: &str, commit: String) {
        if let Some(state) = self.states.get_mut(task) {
            *state = GroupItemState::Merged { commit };
        }
    }

    /// Marks `task` as ended without merging (e.g. an open PR, which does not unblock dependents).
    pub fn mark_unmerged(&mut self, task: &str, reason: String) {
        if let Some(state) = self.states.get_mut(task) {
            *state = GroupItemState::Unmerged { reason };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(key: &str, status: &str, blocked_by: &[&str]) -> GroupTask {
        GroupTask {
            key: key.to_string(),
            status: status.to_string(),
            blocked_by: blocked_by.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn runs_three_tasks_under_cap_and_waits_for_merged_ancestor() {
        let tasks = vec![
            task("a", "ready", &[]),
            task("b", "ready", &[]),
            task("c", "ready", &["a"]),
        ];
        let mut group = GroupState::plan(tasks, 2).unwrap();
        let ancestors = BTreeSet::from(["c1".to_string()]);
        let check = |c: &str| ancestors.contains(c);

        assert_eq!(group.next_to_start(check), vec!["a", "b"]);
        group.mark_running("a", "run-1".to_string());
        group.mark_running("b", "run-2".to_string());
        assert!(group.next_to_start(check).is_empty());

        // An open PR (unmerged) does not unblock `c`.
        group.mark_unmerged("a", "open PR".to_string());
        assert!(group.next_to_start(check).is_empty());

        // A merged commit not on the line's ref does not unblock `c`.
        group.mark_merged("a", "other-branch".to_string());
        assert!(group.next_to_start(check).is_empty());

        // Once `a` is merged at an ancestor commit, `c` starts.
        group.mark_merged("a", "c1".to_string());
        assert_eq!(group.next_to_start(check), vec!["c"]);
    }

    #[test]
    fn refuses_non_ready_tasks_and_cycles_by_name() {
        let err = GroupState::plan(vec![task("a", "active", &[])], 2).unwrap_err();
        assert_eq!(
            err,
            GroupError::NotReady {
                task: "a".to_string(),
                status: "active".to_string(),
            }
        );

        let cycle = GroupState::plan(
            vec![task("x", "ready", &["y"]), task("y", "ready", &["x"])],
            2,
        )
        .unwrap_err();
        assert_eq!(
            cycle,
            GroupError::Cycle {
                tasks: vec!["x".to_string(), "y".to_string()],
            }
        );
    }

    #[test]
    fn survives_restart_round_trip() {
        let mut group =
            GroupState::plan(vec![task("a", "ready", &[]), task("b", "ready", &["a"])], 1)
                .unwrap();
        group.mark_running("a", "run-10".to_string());
        let saved = serde_json::to_string(&group).unwrap();
        let mut restored: GroupState = serde_json::from_str(&saved).unwrap();
        assert!(restored.next_to_start(|_| true).is_empty());
        restored.mark_merged("a", "abc".to_string());
        assert_eq!(restored.next_to_start(|c| c == "abc"), vec!["b"]);
    }
}
