//! The other refs a run moved (ts-0258-ue; Stage 3e, "The snapshot's sandbox settings"): the refs of the main checkout
//! are read when the agent is about to start and again when its phase ends, and a ref other than the run's own branch
//! that changed is a finding on the run. The reading, the bound and the comparison are in [`crate::ref_watch`]; this
//! is where a run uses them.
//!
//! - **Launch.** [`FileRuns::record_refs_at_launch`] keeps the read in the run's context, which is stored with it, so a
//!   daemon that starts again between the start and the end still compares against the launch state. A phase that
//!   resumes after a pause does not read again.
//! - **End.** [`FileRuns::check_other_refs`] runs in the phase's end hook, whatever way the phase ended, before the
//!   run's final state and its review item. It reads once, compares, and keeps the findings in the context. Each is
//!   also a `guard.decision` of layer `harness`, verdict `deny` and scope `run` ([`crate::ref_watch::decision_rule`]
//!   says how the rule names the ref), so the run's record has it beside the other answers.
//! - **A run that moved nothing else** has no finding, no decision, and no call beyond the two reads.

use super::{Live, RunContext};
use crate::phases::Phases;
use crate::ref_watch::{LIMITS, RefsRead, carry_own_move, compare, decision_rule};
use crate::workspace::BuiltinWorkspace;
use collide_core::change::{Actor, ActorKind};
use collide_core::events::{EventBody, GuardLayer, GuardScope, GuardVerdict};
use collide_core::owner::RefFinding;

impl super::FileRuns {
    /// Reads the repository's branches and tags into the run's context, unless the run has them (a start that is tried
    /// again, as after a pause for disk or while a cache is made, keeps its first read). A read that fails or is cut is
    /// kept as such: the end says the refs were not checked.
    pub(super) fn record_refs_at_launch(&self, workspace: &BuiltinWorkspace, ctx: &mut RunContext) {
        if ctx.refs_at_launch.is_some() {
            return;
        }
        let read = workspace.read_refs(LIMITS);
        if let RefsRead::Unchecked { reason } = &read {
            self.log(&format!("run {}: {reason}", ctx.run));
        }
        ctx.refs_at_launch = Some(read);
    }

    /// Compares the refs now with the launch state, once, when the run's phase ends. A run with no launch state (from
    /// before it was kept, or compared already) is skipped.
    pub(super) fn check_other_refs(&self, phases: &Phases, live: &mut Live) {
        let Some(before) = live.ctx.refs_at_launch.take() else {
            return;
        };
        let run = live.ctx.run.clone();
        let own_branch = format!("refs/heads/{}", live.ctx.branch);
        let after = live.workspace.read_refs(LIMITS);
        let workspace = &live.workspace;
        let findings = compare(&before, &after, &own_branch, &|| {
            workspace.checked_out_branches(LIMITS.timeout)
        });
        for finding in &findings {
            self.log(&format!("run {run}: {}", finding_log(finding)));
            self.record_ref_decision(phases, &run, &live.ctx.phase_id(), finding);
        }
        // A run of several phases is compared at the end of each.
        live.ctx.ref_findings.extend(findings);
    }

    /// Writes the finding as a decision of the harness. It holds names only: no command, and the rule is not the ref's
    /// exact name.
    fn record_ref_decision(&self, phases: &Phases, run: &str, phase: &str, finding: &RefFinding) {
        let written = phases.append_event(
            Actor {
                kind: ActorKind::Workflow,
                run: Some(run.to_string()),
                phase: Some(phase.to_string()),
            },
            EventBody::GuardDecision {
                run: run.to_string(),
                phase: phase.to_string(),
                tool_call_id: String::new(),
                layer: GuardLayer::Harness,
                verdict: GuardVerdict::Deny,
                rule: Some(decision_rule(finding)),
                scope: GuardScope::Run,
                actor: ActorKind::Workflow,
                program: None,
                host: None,
            },
        );
        if let Err(error) = written {
            self.log(&format!(
                "run {run}: the decision on a moved ref was not recorded: {error}"
            ));
        }
    }

    /// An accept of `accepted` moved `name` from `before` to `after` in `repo`: every other run of that repository that
    /// had it at `before` since its launch has it at `after` ([`crate::ref_watch::carry_own_move`]), stored, so its end
    /// does not flag Collide's own merge. The caller holds the merge lock and no run's lock, and the runs are locked
    /// one at a time: an accept takes the merge lock before its run's, so no two locks are ever waited for the other
    /// way.
    pub(super) fn carry_own_move(
        &self,
        accepted: &str,
        repo: &str,
        name: &str,
        before: &str,
        after: &str,
    ) {
        let others: Vec<_> = super::locked(&self.live)
            .iter()
            .filter(|(run, _)| run.as_str() != accepted)
            .map(|(_, live)| std::sync::Arc::clone(live))
            .collect();
        for live in others {
            let mut live = super::locked(&live);
            if live.ctx.repo != repo {
                continue;
            }
            let Some(read) = live.ctx.refs_at_launch.as_mut() else {
                continue;
            };
            if carry_own_move(read, name, before, after) {
                self.save(&live.ctx);
            }
        }
    }

    /// What the run changed among the refs of the main checkout, for a run the daemon holds a context of. Empty when it
    /// changed none.
    pub fn ref_findings_of(&self, run: &str) -> Vec<RefFinding> {
        self.live_of(run)
            .map(|live| super::locked(&live).ctx.ref_findings.clone())
            .unwrap_or_default()
    }
}

/// A finding as the daemon's log says it. A ref's name is the person's own text, so it is cut at a line end.
fn finding_log(finding: &RefFinding) -> String {
    match finding {
        RefFinding::Moved { name, .. } => format!("it moved {}", printable(name)),
        RefFinding::Created { name, .. } => format!("it created {}", printable(name)),
        RefFinding::Deleted { name, .. } => format!("it deleted {}", printable(name)),
        RefFinding::More { count } => format!("{count} more refs changed"),
        RefFinding::NotChecked { reason } => format!("the refs were not checked: {reason}"),
    }
}

fn printable(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}
