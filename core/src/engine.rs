//! The workflow engine (0.7, 0.4; Stage 8): executes the transition table of a workflow against its collaborators
//! ([`AgentAdapter`], [`HookRunner`], [`TaskProvider`]) with zero IO, so tests drive full workflows (`collide/quick`,
//! `collide/review`, fixture review loops and PR-CI loops) with fakes, and the daemon drives real runs through the
//! same engine.

use crate::adapter::{
    AgentAdapter, ConfigPath, ConfigRoot, PhaseFailure, PhaseOutcome, refuse_unmet_capabilities,
};
use crate::agent::{AgentEvent, ModelRef, ToolKind};
use crate::change::{Actor, ActorKind, Change, FieldDiff, ItemState, Via};
use crate::domain::{ArmRef, AskHumanCause, CachedTask, PhaseRun, Run, RunTask, TrustLevel};
use crate::events::{Event, EventBody, StepKind};
use crate::hook::{
    HOOK_PROTOCOL, HookInput, HookKind, HookState, HookStatus, HookTask,
};
use crate::item::{Category, OpDecl, StatusDecl};
use crate::non_empty::NonEmpty;
use crate::owner::{AnswerKind, QueueItem, QueueKind};
use crate::pack::{Binding, HookEntry, PackManifest, ProtectedPaths, Role, StartAt};
use crate::points::Point;
use crate::ports::{HookRequest, HookRunError, HookRunner, ProviderError, TaskProvider};
use crate::provider::{
    ApplyParams, ApplyResult, GetParams, InitializeParams, InitializeResult, Task,
};
use crate::resolve::{
    ImplementationRef, ResolveError, ResolvedImplementations, resolve_implementations,
};
use crate::review_loop::DiffScope;
use crate::run_rules::{Finding, IntegrateAnswer, apply_integrate_answer};
use crate::state::{PhaseState, RunState};
use crate::steps::{PerformError, StepLog, StepRun, StepTarget, run_step};
use crate::transition::{RunVia, run_transition};
use crate::view::MAX_CEL_SOURCE_BYTES;
use crate::workflow::{ASK_HUMAN, Adoption, EndTarget, Phase, Target, Then, Workflow, WorkflowOp};
use crate::workflow_check::{check_adoption, check_launch, validate};
use cel::{Context, Env, Value as CelValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// Step budget for a single workflow `when:` CEL expression evaluation.
const WORKFLOW_CEL_STEP_BUDGET: u64 = 10_000;

/// The engine and what it calls (0.15). `adapters` is keyed by the agent kind a role names (`claude`). The engine
/// holds no process, store or clock: time and storage come in through the values it is given, so a test drives it
/// with fakes.
pub struct Engine<'a> {
    pub adapters: BTreeMap<String, &'a dyn AgentAdapter>,
    pub hooks: &'a dyn HookRunner,
    pub provider: &'a dyn TaskProvider,
}

/// Why the engine refused or could not go on.
#[derive(Debug)]
pub enum EngineError {
    /// A launch or a step is refused, and the message names the field, token, alias or capability.
    Refused {
        message: String,
    },
    Resolve(ResolveError),
    Hook(HookRunError),
    Provider(ProviderError),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::Refused { message } => f.write_str(message),
            EngineError::Resolve(error) => error.fmt(f),
            EngineError::Hook(error) => error.fmt(f),
            EngineError::Provider(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<ResolveError> for EngineError {
    fn from(error: ResolveError) -> Self {
        EngineError::Resolve(error)
    }
}

impl From<HookRunError> for EngineError {
    fn from(error: HookRunError) -> Self {
        EngineError::Hook(error)
    }
}

impl From<ProviderError> for EngineError {
    fn from(error: ProviderError) -> Self {
        EngineError::Provider(error)
    }
}

/// A request to start a run (0.7, `launch` parameters; 0.12, Launch on a line).
#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    pub tasks: Vec<CachedTask>,
    /// `pack/workflow`.
    pub workflow: String,
    /// The line's ref.
    pub line: String,
    pub launch: BTreeMap<String, Value>,
    pub profile: Option<String>,
    /// Starts the run at a named phase and round, in an existing workspace (0.7, Adopting).
    pub adoption: Option<Adoption>,
    /// Experiment arm this run belongs to, if any (0.14). `start: root` is refused for an experiment arm.
    pub experiment: Option<ArmRef>,
    /// Per-board `start` override from settings, if any (0.4; revision 22). Checked against the same refusals.
    pub start_override: Option<StartAt>,
}

/// Where an agent phase starts, as resolved for the run preview (0.4; revision 22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseStart {
    pub phase: String,
    pub start: StartAt,
    /// Warning when the phase starts at the person's checkout (the line root).
    pub warning: Option<String>,
}

/// A flag raised when a root-started agent issues a file-edit tool call targeting a path at the line root
/// outside its worktrees (0.4; revision 22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootEditFlag {
    pub tool_call_id: String,
    pub tool: Option<String>,
    pub path: String,
    pub message: String,
}

/// What the run preview shows before anything starts (0.4, 0.11): the implementations a run will use and the model
/// each role's alias resolved to.
#[derive(Debug, Clone, PartialEq)]
pub struct RunPreview {
    pub implementations: ResolvedImplementations,
    /// Role name (`pack/role`) to the model it runs on.
    pub models: BTreeMap<String, ModelRef>,
    /// Where each agent phase starts, in declaration order (0.4; revision 22).
    pub starts: Vec<PhaseStart>,
    /// Preview warnings (e.g. starting at the person's checkout).
    pub warnings: Vec<String>,
}

/// A phase that has ended, as the engine is told. `token` is the decision script's answer, when the phase has a
/// decision (or human choice).
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseEnded {
    pub phase: String,
    pub round: u32,
    pub outcome: PhaseOutcome,
    pub token: Option<String>,
}

/// What follows a phase (0.7, Outcomes and terminal states).
#[derive(Debug, Clone, PartialEq)]
pub enum Advance {
    /// Another phase, in its round.
    Phase {
        name: String,
        round: u32,
    },
    /// The run ended, with the `end` token it reached.
    Ended {
        outcome: NonEmpty,
    },
    /// The run waits for a person.
    AskHuman {
        cause: AskHumanCause,
    },
    Failed,
    Stopped,
}

/// Where a fan-out stands (0.7, fan-out phases).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FanoutJoin {
    /// Some instances have not ended.
    Waiting { pending: Vec<String> },
    /// Every instance ended. `failed` names the ones that failed; the rest ended.
    Joined {
        ended: Vec<String>,
        failed: Vec<String>,
    },
}

/// A workspace as the `readOnly` check sees it: the head and each tracked or untracked-but-not-ignored file with its
/// hash. Ignored files are out of scope, because a reviewer's own build rebuilds them (0.7, `readOnly`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub head: String,
    pub files: BTreeMap<String, String>,
}

/// How a `readOnly` phase broke its rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOnlyViolation {
    HeadMoved {
        before: String,
        after: String,
    },
    /// Paths that changed, were added or were removed outside the phase's directory.
    FilesChanged {
        paths: Vec<String>,
    },
}

/// What one `on_start` or `on_end` op did on one task (0.4, Lifecycle order).
#[derive(Debug, Clone, PartialEq)]
pub struct OpResult {
    pub op: String,
    /// The task's key.
    pub task: String,
    /// What the step came to. `None`: it did not run, because an earlier step's outcome is unknown.
    pub result: Option<StepRun>,
}

/// One `apply` on one task, as a side-effect step (0.5).
struct ApplyStep<'a> {
    provider: &'a dyn TaskProvider,
    params: ApplyParams,
    declared: &'a InitializeResult,
}

impl StepTarget for ApplyStep<'_> {
    /// Whether the task is at the status the op moves it to. An op that names none (a comment) cannot be checked.
    fn check(&self) -> Finding {
        let unsure = |reason: String| Finding::Inconclusive { reason };
        let declared = self.declared;
        // By category, the status written is the one the provider declares for it.
        let wanted = match self.params.args.get("status") {
            Some(status) => status.as_str(),
            None => self
                .params
                .args
                .get("category")
                .and_then(|value| Category::deserialize(value).ok())
                .and_then(|category| declared.category_status.get(&category))
                .map(String::as_str),
        };
        let category = declared
            .ops
            .iter()
            .find(|decl: &&OpDecl| decl.name == self.params.op)
            .and_then(|decl| decl.moves_to);
        // A `create` makes another task, so this one's status says nothing about it.
        if self.params.op == "create" || (wanted.is_none() && category.is_none()) {
            return unsure(format!(
                "nothing on the task shows whether `{}` was applied",
                self.params.op
            ));
        }
        let get = GetParams {
            id: self.params.id.clone().unwrap_or_default(),
            checkout: self.params.checkout.clone(),
        };
        let task = match self.provider.get(&get) {
            Ok(answer) => match answer.task {
                Some(task) => task,
                None => return unsure(format!("the provider has no task `{}`", get.id)),
            },
            Err(error) => return unsure(error.to_string()),
        };
        let status = &task.state.status;
        let there = match wanted {
            Some(wanted) => status == wanted,
            None => declared
                .statuses
                .iter()
                .any(|decl| &decl.name == status && Some(decl.category) == category),
        };
        if there {
            Finding::Done {
                detail: format!("the task is at `{status}`"),
            }
        } else {
            Finding::NotDone
        }
    }

    fn perform(&self) -> Result<String, PerformError> {
        match self.provider.apply(&self.params) {
            Ok(ApplyResult::Ok { version, .. }) => Ok(version),
            Ok(ApplyResult::Conflict { .. }) => Err(PerformError::Refused(
                "the task changed since it was read".to_string(),
            )),
            Ok(ApplyResult::Refused { message }) => Err(PerformError::Refused(message)),
            Err(error @ ProviderError::Unsupported { .. }) => {
                Err(PerformError::Refused(error.to_string()))
            }
            Err(error) => Err(PerformError::Unsure(error.to_string())),
        }
    }
}

/// The name of the integrate step in a run's event log.
const INTEGRATE_STEP: &str = "integrate";

/// What accepting a run calls (0.4, Lifecycle order). The same value is given again on every poll of a `pending`
/// integrate, also by an engine that started after a restart.
pub struct Accept<'a> {
    /// The run's `integrate` implementation, the one its [`ResolvedImplementations`] name.
    pub integrate: HookRequest,
    /// Looks whether the change is already at the target, with no effect (see [`StepTarget::check`]).
    pub check: &'a dyn Fn() -> Finding,
    /// The `run.after_integrate` handlers, in order.
    pub after: Vec<HookRequest>,
    /// The source's operations, run after `after`.
    pub ops: Vec<WorkflowOp>,
}

/// What one call of [`Engine::integrate`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct Integrated {
    /// The run's state now.
    pub run: RunState,
    /// The integrate step: `Succeeded` carries the merge commit.
    pub integrate: StepRun,
    /// The `after_integrate` handlers that ran, in order. Empty until the integrate is merged.
    pub after: Vec<StepRun>,
    /// What the source's operations did. Empty until the integrate is merged, and after an unknown outcome.
    pub ops: Vec<OpResult>,
}

/// Where an `integrating` run's change waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingAt {
    pub url: String,
    pub head: String,
}

/// The run's state as its log has it: the last `run.transition`. `None` when the log has none.
fn logged_state(events: &[Event], run: &str) -> Option<RunState> {
    events.iter().rev().find_map(|event| match &event.body {
        EventBody::RunTransition { run: id, to, .. } if id == run => Some(to.clone()),
        _ => None,
    })
}

/// Where the change of an `integrating` run waits, from its log alone, so that a restart shows it too. A log whose
/// newest integrate step is a `step.pending` shows it as well: a crash can come before the move to `integrating`. `None`
/// otherwise.
pub fn waiting_at(events: &[Event], run: &str) -> Option<WaitingAt> {
    let newest_is_pending = events
        .iter()
        .rev()
        .find_map(|event| match &event.body {
            EventBody::StepPending {
                kind: StepKind::Integrate,
                ..
            } => Some(true),
            EventBody::StepIntent {
                kind: StepKind::Integrate,
                ..
            }
            | EventBody::StepOutcome {
                kind: StepKind::Integrate,
                ..
            } => Some(false),
            _ => None,
        })
        .unwrap_or(false);
    // A later poll that fails still shows the wait of an `integrating` run.
    if !newest_is_pending && logged_state(events, run) != Some(RunState::Integrating {}) {
        return None;
    }
    events.iter().rev().find_map(|event| match &event.body {
        EventBody::StepPending {
            kind: StepKind::Integrate,
            url,
            head,
            ..
        } => Some(WaitingAt {
            url: url.clone(),
            head: head.clone(),
        }),
        _ => None,
    })
}

/// The integrate hook as a journaled step.
struct IntegrateStepTarget<'a> {
    hooks: &'a dyn HookRunner,
    accept: &'a Accept<'a>,
}

impl StepTarget for IntegrateStepTarget<'_> {
    fn check(&self) -> Finding {
        (self.accept.check)()
    }

    fn perform(&self) -> Result<String, PerformError> {
        let result = match self.hooks.run(&self.accept.integrate) {
            Ok(result) => result,
            Err(error @ HookRunError::NotStarted { .. }) => {
                return Err(PerformError::Refused(error.to_string()));
            }
            Err(error) => return Err(PerformError::Unsure(error.to_string())),
        };
        match IntegrateAnswer::from_result(&result) {
            Ok(IntegrateAnswer::Merged { commit }) => Ok(commit.into()),
            Ok(IntegrateAnswer::Pending { url, head }) => Err(PerformError::Pending {
                url: url.into(),
                head: head.into(),
            }),
            Err(_) if matches!(result.status, HookStatus::Fail | HookStatus::Refused) => {
                Err(PerformError::Refused(result.message))
            }
            // An `error` may have come after the merge, so the world is checked.
            Err(error) => Err(PerformError::Unsure(format!("{error}: {}", result.message))),
        }
    }
}

/// One `after_integrate` handler as a journaled step. Nothing can tell whether a killed one ran.
struct AfterStep<'a> {
    hooks: &'a dyn HookRunner,
    request: &'a HookRequest,
}

impl StepTarget for AfterStep<'_> {
    fn check(&self) -> Finding {
        Finding::Inconclusive {
            reason: "a hook's effect cannot be checked".to_string(),
        }
    }

    fn perform(&self) -> Result<String, PerformError> {
        match self.hooks.run(self.request) {
            Ok(result) if result.status == HookStatus::Ok => Ok(result.message),
            Ok(result) => Err(PerformError::Refused(result.message)),
            Err(error @ HookRunError::NotStarted { .. }) => {
                Err(PerformError::Refused(error.to_string()))
            }
            Err(error) => Err(PerformError::Unsure(error.to_string())),
        }
    }
}

impl Engine<'_> {
    /// Accepts a finished run, or polls an `integrating` one (0.4; R5). It calls the run's `integrate`:
    /// - `pending` leaves the run `integrating`, and nothing else runs;
    /// - `merged` takes it back to `ended`, then runs `accept.after`, then `accept.ops`.
    ///
    /// The run's state and every step are read from and written to `log`, the run's event log, so the same call
    /// after a restart goes on from there and repeats nothing that succeeded. `run.state` counts only while the log
    /// has no `run.transition` of this run.
    pub fn integrate(
        &self,
        run: &Run,
        accept: &Accept,
        log: &dyn StepLog,
        declared: &InitializeResult,
    ) -> Result<Integrated, EngineError> {
        let refused = |message| EngineError::Refused { message };
        let named = match &run.implementations.integrate {
            Some(ImplementationRef::Pack { pack, name }) => format!("{pack}/{name}"),
            _ => return Err(refused(format!("run `{}` has no integrate", run.id))),
        };
        let asked = &accept.integrate.input.hook;
        if *asked != named {
            return Err(refused(format!(
                "run `{}` integrates with `{named}`, not `{asked}`",
                run.id
            )));
        }
        let events = log.events().map_err(refused)?;
        let state = logged_state(&events, &run.id).unwrap_or_else(|| run.state.clone());
        // `integrating` does not keep the outcome, so it comes from the move that entered it.
        let outcome = match &state {
            RunState::Ended { outcome } => Some(outcome.clone()),
            _ => events.iter().rev().find_map(|event| match &event.body {
                EventBody::RunTransition {
                    run: id,
                    from: Some(RunState::Ended { outcome }),
                    ..
                } if *id == run.id => Some(outcome.clone()),
                _ => None,
            }),
        };
        // Refused before the hook is called: only a finished run is accepted.
        let probe = RunState::Integrating {};
        run_transition(&state, &probe, RunVia::IntegrateAnswer)
            .map_err(|error| refused(format!("an integrate was refused: {error}")))?;
        let outcome = outcome
            .ok_or_else(|| refused(format!("run `{}`: the log has no outcome for it", run.id)))?;

        let target = IntegrateStepTarget {
            hooks: self.hooks,
            accept,
        };
        let integrate = run_step(
            log,
            INTEGRATE_STEP,
            StepKind::Integrate,
            &format!("integrate with `{named}`"),
            &target,
        )
        .map_err(refused)?;
        let text = |value: &String| {
            NonEmpty::try_from(value.clone()).map_err(|error| refused(error.to_string()))
        };
        let answer = match &integrate {
            StepRun::Succeeded { detail } => IntegrateAnswer::Merged {
                commit: text(detail)?,
            },
            StepRun::Pending { url, head } => IntegrateAnswer::Pending {
                url: text(url)?,
                head: text(head)?,
            },
            StepRun::Failed { .. } | StepRun::OutcomeUnknown(_) => {
                return Ok(Integrated {
                    run: state,
                    integrate,
                    after: Vec::new(),
                    ops: Vec::new(),
                });
            }
        };
        let next = apply_integrate_answer(&state, &answer, &outcome)
            .map_err(|error| refused(error.to_string()))?;
        if next.run != state {
            log.append(EventBody::RunTransition {
                run: run.id.clone(),
                from: Some(state),
                to: next.run.clone(),
            })
            .map_err(refused)?;
        }
        let mut integrated = Integrated {
            run: next.run,
            integrate,
            after: Vec::new(),
            ops: Vec::new(),
        };
        if !matches!(answer, IntegrateAnswer::Merged { .. }) {
            return Ok(integrated);
        }
        for (index, request) in accept.after.iter().enumerate() {
            let hook = &request.input.hook;
            let step = run_step(
                log,
                &format!("after_integrate-{index}-{hook}"),
                StepKind::AfterIntegrateHook,
                &format!("run `{hook}`"),
                &AfterStep {
                    hooks: self.hooks,
                    request,
                },
            )
            .map_err(refused)?;
            let unknown = matches!(step, StepRun::OutcomeUnknown(_));
            integrated.after.push(step);
            // What follows may build on it, so it waits for the person.
            if unknown {
                return Ok(integrated);
            }
        }
        integrated.ops = self.run_workflow_ops(
            "on_integrate",
            &accept.ops,
            run,
            Some(outcome.as_str()),
            log,
            declared,
        )?;
        Ok(integrated)
    }

    /// Everything a launch refuses, before anything starts (0.7, 0.3):
    /// - validates workflow structure (`workflow_check::validate`) and launch rules (`check_launch`);
    /// - validates `adoption` when present (`check_adoption`);
    /// - resolves `workspace:` and `integrate:` implementations (`resolve_implementations`);
    /// - checks every task against `workflow.accepts` (`sources` and `fields`);
    /// - checks every role referenced by `Phase::Agent` phases against loaded packs and adapter capabilities.
    pub fn preview(
        &self,
        request: &RunRequest,
        workflow: &Workflow,
        packs: &BTreeMap<String, PackManifest>,
    ) -> Result<RunPreview, Vec<EngineError>> {
        let mut errors: Vec<EngineError> = Vec::new();

        if request.tasks.is_empty() {
            errors.push(EngineError::Refused {
                message: "a run needs at least one task".to_string(),
            });
        }

        if let Err(wf_errors) = validate(workflow) {
            for e in wf_errors {
                errors.push(EngineError::Refused {
                    message: e.to_string(),
                });
            }
        }
        if let Err(launch_errors) = check_launch(workflow) {
            for e in launch_errors {
                errors.push(EngineError::Refused {
                    message: e.to_string(),
                });
            }
        }
        if let Some(adoption) = &request.adoption
            && let Err(err) = check_adoption(workflow, adoption)
        {
            errors.push(EngineError::Refused {
                message: err.to_string(),
            });
        }

        let implementations = match resolve_implementations(&request.workflow, workflow, packs) {
            Ok(resolved) => Some(resolved),
            Err(err) => {
                errors.push(EngineError::Resolve(err));
                None
            }
        };

        let workflow_pack = request.workflow.split_once('/').map(|(p, _)| p);

        // A workflow that uses `task.*` is only defined for a single task (0.5, 0.7).
        if request.tasks.len() > 1
            && let Some(tag) = workflow_task_ref(workflow, workflow_pack, packs)
        {
            errors.push(EngineError::Refused {
                message: format!(
                    "workflow `{}` uses `{tag}`, which is only defined for a single task (got {} tasks)",
                    request.workflow,
                    request.tasks.len()
                ),
            });
        }

        let declared = if !workflow.on_start.is_empty() || !workflow.on_end.is_empty() {
            self.provider
                .initialize(&InitializeParams {
                    config: BTreeMap::new(),
                    root: String::new(),
                    board: None,
                })
                .ok()
        } else {
            None
        };

        // Check `accepts`: sources, required fields, and required workflow operations per task.
        for cached in &request.tasks {
            for message in check_task_accepts(
                &request.workflow,
                workflow,
                &cached.source,
                &cached.task,
                declared.as_ref(),
            ) {
                errors.push(EngineError::Refused { message });
            }
        }

        // Check roles, adapters, capabilities, start locations, and collect model refs.
        let mut models = BTreeMap::new();
        let mut starts = Vec::new();
        let mut warnings = Vec::new();
        for (phase_name, phase) in workflow.phases.iter() {
            let Phase::Agent(agent_phase) = phase else {
                continue;
            };
            let Some((qualified_role, role)) = lookup_role(&agent_phase.role, workflow_pack, packs)
            else {
                // Built-in workflow manifests without embedded roles (e.g. skeleton `collide/quick`)
                // may have roles supplied externally by the host; skip missing role only when `packs`
                // defines no roles at all.
                let any_roles = packs.values().any(|p| !p.roles.is_empty());
                if any_roles {
                    errors.push(EngineError::Refused {
                        message: format!(
                            "workflow `{}` references unknown role `{}`",
                            request.workflow, agent_phase.role
                        ),
                    });
                }
                continue;
            };
            let effective_start = resolve_start(workflow, role, request.start_override.as_ref());
            let start_refusals = check_start_refusals(
                phase_name,
                &qualified_role,
                role,
                &effective_start,
                request.start_override.is_some(),
                agent_phase.sandbox.is_some(),
                request.experiment.is_some(),
                &request.tasks,
            );
            let start_refused = !start_refusals.is_empty();
            for message in start_refusals {
                errors.push(EngineError::Refused { message });
            }
            let warning = (!start_refused && effective_start == StartAt::Root)
                .then(|| root_start_warning(phase_name, workflow));
            if let Some(w) = &warning {
                warnings.push(w.clone());
            }
            starts.push(PhaseStart {
                phase: phase_name.to_string(),
                start: effective_start,
                warning,
            });
            let Some(adapter) = self.adapters.get(&role.agent) else {
                errors.push(EngineError::Refused {
                    message: format!(
                        "role `{qualified_role}` requires agent `{}`, which is not registered",
                        role.agent
                    ),
                });
                continue;
            };
            if !role.read_only && !adapter.supports_mutating_roles() {
                errors.push(EngineError::Refused {
                    message: format!(
                        "role `{qualified_role}` is mutating (`readOnly: false`), but agent `{}` is scoped strictly to read-only review roles",
                        role.agent
                    ),
                });
            }
            if let Err(refusals) =
                refuse_unmet_capabilities(&role.agent, &adapter.capabilities(), &role.require)
            {
                for r in refusals {
                    errors.push(EngineError::Refused {
                        message: format!("role `{qualified_role}`: {r}"),
                    });
                }
            }
            if let Some(model_alias) = &role.model {
                models.insert(
                    qualified_role,
                    ModelRef {
                        name: model_alias.clone(),
                        id: None,
                    },
                );
            }
        }

        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(RunPreview {
            implementations: implementations.expect("present when no errors"),
            models,
            starts,
            warnings,
        })
    }

    /// Starts a run: builds the [`Run`] record at the workflow's first phase (round 1) and runs `on_start` ops
    /// through [`Engine::run_workflow_ops`]. `log` is the run's event log, and `declared` what the provider answered to
    /// `initialize`. The run comes back with what each op did, so a failed or unknown one does not lose its record.
    pub fn start_run(
        &self,
        request: &RunRequest,
        workflow: &Workflow,
        preview: &RunPreview,
        log: &dyn StepLog,
        declared: &InitializeResult,
    ) -> Result<(Run, Vec<OpResult>), EngineError> {
        let start_phase = workflow.start_phase().ok_or_else(|| EngineError::Refused {
            message: format!("workflow `{}` declares no start phase", request.workflow),
        })?;
        let run = build_run(request, preview, start_phase, 1);
        let results =
            self.run_workflow_ops("on_start", &workflow.on_start, &run, None, log, declared)?;
        Ok((run, results))
    }

    /// [`advance`], for a [`Run`] the engine holds.
    pub fn advance(
        &self,
        workflow: &Workflow,
        run: &Run,
        ended: &PhaseEnded,
    ) -> Result<Advance, EngineError> {
        advance(workflow, &run.workflow, &run.rounds, ended)
    }

    /// Joins a fan-out's instances (0.7): returns [`FanoutJoin::Waiting`] while any instance is non-terminal, and
    /// [`FanoutJoin::Joined`] once all instances have settled, listing `ended` and `failed` separately.
    pub fn join_fanout(&self, phase: &PhaseRun) -> Result<FanoutJoin, EngineError> {
        let mut pending = Vec::new();
        let mut ended = Vec::new();
        let mut failed = Vec::new();
        for inst in &phase.instances {
            match inst.state {
                PhaseState::Pending {} | PhaseState::Running {} | PhaseState::Paused { .. } => {
                    pending.push(inst.id.clone());
                }
                PhaseState::Ended {} => ended.push(inst.id.clone()),
                PhaseState::Failed { .. } | PhaseState::Stopped {} | PhaseState::Lost {} => {
                    failed.push(inst.id.clone());
                }
            }
        }
        if !pending.is_empty() {
            Ok(FanoutJoin::Waiting { pending })
        } else {
            Ok(FanoutJoin::Joined { ended, failed })
        }
    }

    /// Starts a run at a named phase and round in an existing workspace (0.7, Adopting), after
    /// [`crate::workflow_check::check_adoption`] has accepted the phase and round.
    pub fn adopt(
        &self,
        request: &RunRequest,
        workflow: &Workflow,
        preview: &RunPreview,
    ) -> Result<Run, EngineError> {
        let adoption = request
            .adoption
            .as_ref()
            .ok_or_else(|| EngineError::Refused {
                message: "adopt requires `request.adoption` to name a phase and round".to_string(),
            })?;
        check_adoption(workflow, adoption).map_err(|err| EngineError::Refused {
            message: err.to_string(),
        })?;
        Ok(build_run(request, preview, &adoption.phase, adoption.round))
    }

    /// Runs `on_start` or `on_end` ops through the provider's `apply` (0.4, Lifecycle order).
    ///
    /// Each op's optional `when:` CEL clause is evaluated with `outcome` bound (when present). A refusal from the
    /// provider is recorded in the returned [`OpResult`] and skips only that task. After an unknown outcome nothing
    /// more runs, and each op and task left is returned with no result.
    pub fn run_workflow_ops(
        &self,
        list: &str,
        ops: &[WorkflowOp],
        run: &Run,
        outcome: Option<&str>,
        log: &dyn StepLog,
        declared: &InitializeResult,
    ) -> Result<Vec<OpResult>, EngineError> {
        let empty = BTreeMap::new();
        self.run_workflow_ops_with_packs(list, ops, run, outcome, log, declared, &empty)
    }

    /// Runs `on_start` or `on_end` ops, firing `task.before_status` against every matching binding in `packs` before
    /// each status-moving op applies to a task (0.4, Lifecycle order). A blocking verdict (`Refused`, `Fail`, `Error`,
    /// or `Unverified`) stops the chain and skips applying that op to that task.
    #[allow(clippy::too_many_arguments)]
    pub fn run_workflow_ops_with_packs(
        &self,
        list: &str,
        ops: &[WorkflowOp],
        run: &Run,
        outcome: Option<&str>,
        log: &dyn StepLog,
        declared: &InitializeResult,
        packs: &BTreeMap<String, PackManifest>,
    ) -> Result<Vec<OpResult>, EngineError> {
        // Nothing keeps hook outputs yet, so `state` is empty here.
        let vars = lifecycle_when_vars(&run.launch, outcome);
        let mut results = Vec::new();
        // A later op may build on one with an unknown outcome, so it waits with it.
        let mut blocked = false;
        for (index, op) in ops.iter().enumerate() {
            if let Some(when_expr) = &op.when
                && !eval_workflow_when(when_expr, &vars)?
            {
                continue;
            }
            for task in &run.tasks {
                if blocked {
                    results.push(OpResult {
                        op: op.op.clone(),
                        task: task.key.clone(),
                        result: None,
                    });
                    continue;
                }
                let id = task
                    .key
                    .split_once(':')
                    .map(|(_, id)| id)
                    .unwrap_or(&task.key)
                    .to_string();
                let current_task = self
                    .provider
                    .get(&GetParams {
                        id: id.clone(),
                        checkout: None,
                    })
                    .ok()
                    .and_then(|got| got.task);
                if let Some(current) = current_task.as_ref()
                    && let Some(target) = op_target_status(op, current.kind.as_deref(), declared)
                    && let Err(message) =
                        self.fire_before_status(run, op, current, &target, declared, packs, log)
                {
                    results.push(OpResult {
                        op: op.op.clone(),
                        task: task.key.clone(),
                        result: Some(StepRun::Failed { message }),
                    });
                    continue;
                }
                let target = ApplyStep {
                    provider: self.provider,
                    params: ApplyParams {
                        op: op.op.clone(),
                        id: Some(id.clone()),
                        args: op.args.clone(),
                        version: None,
                        checkout: None,
                        actor: None,
                    },
                    declared,
                };
                let result = run_step(
                    log,
                    &format!("{list}-{index}-{}", task.key),
                    StepKind::SourceOp,
                    &format!("apply `{}` to task `{id}`", op.op),
                    &target,
                )
                .map_err(|message| EngineError::Refused { message })?;
                blocked = matches!(result, StepRun::OutcomeUnknown(_));
                results.push(OpResult {
                    op: op.op.clone(),
                    task: task.key.clone(),
                    result: Some(result),
                });
            }
        }
        Ok(results)
    }

    /// Fires `task.before_status` for one task and every matching binding in `packs`. Returns `Err(message)` when a
    /// handler refuses, fails, errors, or returns `unverified`.
    #[allow(clippy::too_many_arguments)]
    fn fire_before_status(
        &self,
        run: &Run,
        op: &WorkflowOp,
        task: &Task,
        target: &ItemState,
        _declared: &InitializeResult,
        packs: &BTreeMap<String, PackManifest>,
        log: &dyn StepLog,
    ) -> Result<(), String> {
        let bindings = matching_before_status_bindings(packs, target.category);
        if bindings.is_empty() {
            return Ok(());
        }
        let actor = Actor {
            kind: ActorKind::Workflow,
            run: Some(run.id.clone()),
            phase: None,
        };
        let change = before_status_change(op, task, target, actor);
        let hook_task = hook_task_of(task);
        let mut point_state: BTreeMap<String, Value> = BTreeMap::new();
        for (pack_name, binding, mut entry, handler_name) in bindings {
            if binding.timeout.is_some() {
                entry.timeout = binding.timeout;
            }
            let input = HookInput {
                protocol: HOOK_PROTOCOL,
                hook: format!("{pack_name}/{handler_name}"),
                pack: pack_name.to_string(),
                workflow: Some(run.workflow.clone()),
                board: String::new(),
                line: run.line.clone(),
                experiment: None,
                run: Some(run.id.clone()),
                launch: run.launch.clone(),
                config: BTreeMap::new(),
                tasks: vec![hook_task.clone()],
                phase: None,
                workspace: None,
                history: Vec::new(),
                state: HookState {
                    run: BTreeMap::new(),
                    workspace: BTreeMap::new(),
                    point: point_state.clone(),
                },
                change: Some(change.clone()),
                latest_run: None,
            };
            let request = HookRequest {
                entry,
                kind: HookKind::Point,
                input,
            };
            let result = self.hooks.run(&request).map_err(|error| {
                format!(
                    "task.before_status handler `{pack_name}/{handler_name}` failed to run: {error}"
                )
            })?;
            let _ = log.append(EventBody::GateVerdict {
                pack: pack_name.to_string(),
                gate: handler_name.clone(),
                status: result.status,
                run: Some(run.id.clone()),
                phase: None,
                point: Some(Point::TaskBeforeStatus),
                message: result.message.clone(),
            });
            if matches!(
                result.status,
                HookStatus::Refused | HookStatus::Fail | HookStatus::Error | HookStatus::Unverified
            ) {
                return Err(if result.message.is_empty() {
                    format!(
                        "task.before_status refused by `{pack_name}/{handler_name}` ({:?})",
                        result.status
                    )
                } else {
                    result.message
                });
            }
            for (k, v) in result.outputs {
                point_state.insert(k, v);
            }
        }
        Ok(())
    }
}

/// The ops that apply to an item of `kind`: the provider's own, then the kind's (a kind's op of one name replaces
/// the provider's).
pub fn applicable_ops(init: &InitializeResult, kind: Option<&str>) -> Vec<OpDecl> {
    let mut ops = init.ops.clone();
    if let Some(decl) = init
        .kinds
        .iter()
        .find(|decl| Some(decl.name.as_str()) == kind)
    {
        for op in &decl.ops {
            ops.retain(|existing| existing.name != op.name);
            ops.push(op.clone());
        }
    }
    ops
}

/// The lowercase wire name of `category` (e.g. `"active"`, `"review"`).
pub fn category_name(category: Category) -> &'static str {
    match category {
        Category::Backlog => "backlog",
        Category::Ready => "ready",
        Category::Active => "active",
        Category::Review => "review",
        Category::Done => "done",
        Category::Dropped => "dropped",
    }
}

/// Checks whether `workflow` accepts `task` from `source`: `accepts.sources`, `accepts.fields`, and (when `declared`
/// is given) every operation and category/status used by `on_start` and `on_end`. Returns one clear message per lack.
pub fn check_task_accepts(
    workflow_name: &str,
    workflow: &Workflow,
    source: &str,
    task: &Task,
    declared: Option<&InitializeResult>,
) -> Vec<String> {
    let mut lacks = Vec::new();
    if let Some(accepts) = &workflow.accepts {
        if !accepts.sources.is_empty() && !accepts.sources.iter().any(|s| s == source) {
            lacks.push(format!(
                "workflow `{workflow_name}` does not accept task `{}` from source `{source}`",
                task.id
            ));
        }
        for field in &accepts.fields {
            let has_field =
                task.template_fields.contains_key(field) || task.fields.contains_key(field);
            if !has_field {
                lacks.push(format!(
                    "workflow `{workflow_name}` requires field `{field}`, which task `{}` lacks",
                    task.id
                ));
            }
        }
    }
    if let Some(init) = declared {
        let ops = applicable_ops(init, task.kind.as_deref());
        let mut seen = BTreeSet::new();
        for op in workflow.on_start.iter().chain(&workflow.on_end) {
            let Some(decl) = ops.iter().find(|decl| decl.name == op.op) else {
                if seen.insert(op.op.clone()) {
                    lacks.push(format!(
                        "workflow `{workflow_name}` requires operation `{}`, which source `{source}` lacks for task `{}`",
                        op.op, task.id
                    ));
                }
                continue;
            };
            if let Some(category_val) = op.args.get("category") {
                let category_prop = decl
                    .args
                    .as_ref()
                    .and_then(|schema| schema.get("properties"))
                    .and_then(Value::as_object)
                    .map(|props| props.get("category"));
                if matches!(category_prop, Some(None)) {
                    lacks.push(format!(
                        "workflow `{workflow_name}` uses operation `{}` with `category`, which task `{}` does not support",
                        op.op, task.id
                    ));
                    continue;
                }
                let Ok(category) = Category::deserialize(category_val) else {
                    lacks.push(format!(
                        "workflow `{workflow_name}` uses unknown category `{category_val}` in operation `{}`",
                        op.op
                    ));
                    continue;
                };
                let name = category_name(category);
                if let Some(allowed) = category_prop
                    .flatten()
                    .and_then(|schema| schema.get("enum"))
                    .and_then(Value::as_array)
                    && !allowed.iter().any(|v| v.as_str() == Some(name))
                {
                    lacks.push(format!(
                        "workflow `{workflow_name}` moves to category `{name}`, which operation `{}` does not accept for task `{}`",
                        op.op, task.id
                    ));
                    continue;
                }
                let has_category = match kind_statuses(init, task.kind.as_deref()) {
                    Some(statuses) => statuses.iter().any(|s| s.category == category),
                    None => {
                        init.category_status.contains_key(&category)
                            || init.statuses.iter().any(|s| s.category == category)
                    }
                };
                if !has_category {
                    lacks.push(format!(
                        "workflow `{workflow_name}` moves to category `{name}`, which source `{source}` has no status for"
                    ));
                }
            }
            if let Some(status_name) = op.args.get("status").and_then(Value::as_str) {
                let statuses = kind_statuses(init, task.kind.as_deref()).unwrap_or(&init.statuses);
                if !statuses.iter().any(|s| s.name == status_name) {
                    lacks.push(format!(
                        "workflow `{workflow_name}` sets status `{status_name}`, which source `{source}` lacks for task `{}`",
                        task.id
                    ));
                }
            }
        }
    }
    lacks
}

fn kind_statuses<'a>(init: &'a InitializeResult, kind: Option<&str>) -> Option<&'a [StatusDecl]> {
    init.kinds
        .iter()
        .find(|k| Some(k.name.as_str()) == kind)
        .map(|k| k.statuses.as_slice())
        .filter(|s| !s.is_empty())
}

/// Resolves the target [`ItemState`] of a status-moving [`WorkflowOp`], or `None` when the op does not declare a
/// status change.
pub fn op_target_status(
    op: &WorkflowOp,
    kind: Option<&str>,
    declared: &InitializeResult,
) -> Option<ItemState> {
    let statuses = kind_statuses(declared, kind).unwrap_or(&declared.statuses);
    if let Some(status) = op.args.get("status").and_then(Value::as_str) {
        return statuses
            .iter()
            .find(|decl| decl.name == status)
            .map(|decl| ItemState {
                status: decl.name.clone(),
                category: decl.category,
            });
    }
    if let Some(category_val) = op.args.get("category") {
        let category = Category::deserialize(category_val).ok()?;
        let status_name = declared.category_status.get(&category).cloned();
        let decl = status_name
            .as_deref()
            .and_then(|name| statuses.iter().find(|d| d.name == name))
            .or_else(|| statuses.iter().find(|d| d.category == category));
        return decl.map(|decl| ItemState {
            status: decl.name.clone(),
            category: decl.category,
        });
    }
    let ops = applicable_ops(declared, kind);
    let moves_to = ops.iter().find(|d| d.name == op.op)?.moves_to?;
    statuses
        .iter()
        .find(|d| d.category == moves_to)
        .map(|decl| ItemState {
            status: decl.name.clone(),
            category: decl.category,
        })
}

/// Every binding in `packs` on `point` that matches `match_key` (by `match:` when set, or all when unset).
pub fn matching_point_bindings<'a>(
    packs: &'a BTreeMap<String, PackManifest>,
    point: Point,
    match_key: Option<&str>,
) -> Vec<(&'a str, &'a Binding, HookEntry, String)> {
    let point_name = point.name();
    let mut found = Vec::new();
    for (pack_name, manifest) in packs {
        for binding in &manifest.bindings {
            if binding.point != point_name {
                continue;
            }
            if let Some(matches) = &binding.matches {
                let Some(key) = match_key else {
                    continue;
                };
                if !matches.iter().any(|m| m == key) {
                    continue;
                }
            }
            if let Some(gate) = &binding.gate {
                if let Some(entry) = manifest.gates.get(gate) {
                    found.push((pack_name.as_str(), binding, entry.clone(), gate.clone()));
                }
            } else if let Some(script) = &binding.script {
                let entry = HookEntry {
                    script: script.clone(),
                    timeout: binding.timeout,
                    grace: None,
                    outputs: BTreeMap::new(),
                };
                found.push((pack_name.as_str(), binding, entry, script.clone()));
            }
        }
    }
    found
}

/// Every binding in `packs` on `task.before_status` that matches `category` (by `match:` when set, or all when unset).
pub fn matching_before_status_bindings(
    packs: &BTreeMap<String, PackManifest>,
    category: Category,
) -> Vec<(&str, &Binding, HookEntry, String)> {
    matching_point_bindings(packs, Point::TaskBeforeStatus, Some(category_name(category)))
}

/// Builds the [`Change`] payload passed to a `task.before_status` handler before a workflow op applies.
pub fn before_status_change(
    op: &WorkflowOp,
    task: &Task,
    target: &ItemState,
    actor: Actor,
) -> Change {
    let category_moved = task.state.category != target.category;
    let mut diff = BTreeMap::new();
    if task.state.status != target.status {
        diff.insert(
            "status".to_string(),
            FieldDiff::Changed {
                from: Value::String(task.state.status.clone()),
                to: Value::String(target.status.clone()),
            },
        );
    }
    Change {
        op: Some(op.op.clone()),
        args: op.args.clone(),
        from: Some(task.state.clone()),
        to: Some(target.clone()),
        diff,
        category_moved,
        via: Via::Workflow,
        actor,
        batch: None,
        effects: Vec::new(),
        effect_of: None,
        renamed: Vec::new(),
        checkout: task.checkout.clone(),
        files: Vec::new(),
    }
}

/// Converts a provider [`Task`] to a body-free [`HookTask`] for point hook stdin.
pub fn hook_task_of(task: &Task) -> HookTask {
    let short_id = task
        .key
        .split_once(':')
        .map(|(_, id)| id)
        .unwrap_or(&task.id)
        .to_string();
    HookTask {
        key: task.key.clone(),
        short_id,
        kind: task.kind.clone().unwrap_or_else(|| "task".to_string()),
        state: task.state.clone(),
        path: task.path.clone().unwrap_or_default(),
        template_fields: task.template_fields.clone(),
        fields: task.fields.clone(),
        links: Vec::new(),
    }
}

/// Returns the first `task.*` (or `task`) template reference found in `workflow`'s phase labels, phase `env`,
/// fan-out instance labels, or referenced role `env`, or `None` when none is used.
pub fn workflow_task_ref(
    workflow: &Workflow,
    workflow_pack: Option<&str>,
    packs: &BTreeMap<String, PackManifest>,
) -> Option<String> {
    let find_in = |text: &str| -> Option<String> {
        let mut rest = text;
        while let Some(start) = rest.find("{{") {
            let body_start = start + 2;
            let Some(end_rel) = rest[body_start..].find("}}") else {
                break;
            };
            let body = rest[body_start..body_start + end_rel].trim();
            if body == "task" || body.starts_with("task.") {
                return Some(body.to_string());
            }
            rest = &rest[body_start + end_rel + 2..];
        }
        None
    };

    for (_name, phase) in workflow.phases.iter() {
        let label = match phase {
            Phase::Agent(p) => p.label.as_deref(),
            Phase::Script(p) => p.label.as_deref(),
            Phase::Wait(p) => p.label.as_deref(),
            Phase::Human(p) => p.label.as_deref(),
        };
        if let Some(found) = label.and_then(find_in) {
            return Some(found);
        }
        let env = match phase {
            Phase::Agent(p) => Some(&p.env),
            Phase::Script(p) => Some(&p.env),
            Phase::Wait(p) => Some(&p.env),
            Phase::Human(_) => None,
        };
        if let Some(env) = env {
            for value in env.values() {
                if let Some(found) = find_in(value) {
                    return Some(found);
                }
            }
        }
        if let Phase::Agent(agent) = phase
            && let Some((_qualified, role)) = lookup_role(&agent.role, workflow_pack, packs)
        {
            for value in role.env.values() {
                if let Some(found) = find_in(value) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn build_run(request: &RunRequest, preview: &RunPreview, phase: &str, round: u32) -> Run {
    let tasks = request
        .tasks
        .iter()
        .map(|cached| RunTask {
            key: cached.task.key.clone(),
            path: cached.task.path.clone(),
            status: cached.task.state.status.clone(),
        })
        .collect();
    let mut rounds = BTreeMap::new();
    rounds.insert(phase.to_string(), round);
    Run {
        id: format!("run-{}", request.workflow.replace('/', "-")),
        tasks,
        line: request.line.clone(),
        snapshot_commit: String::new(),
        workflow: request.workflow.clone(),
        launch: request.launch.clone(),
        workspace: None,
        implementations: preview.implementations.clone(),
        chain_base: None,
        rounds,
        state: RunState::Running {},
        fingerprint: BTreeMap::new(),
        annotations: Vec::new(),
        experiment: request.experiment.clone(),
    }
}

pub fn lookup_role<'a>(
    role_name: &str,
    workflow_pack: Option<&str>,
    packs: &'a BTreeMap<String, PackManifest>,
) -> Option<(String, &'a Role)> {
    if let Some((pack, local)) = role_name.split_once('/') {
        return packs
            .get(pack)
            .and_then(|m| m.roles.get(local))
            .map(|r| (role_name.to_string(), r));
    }
    if let Some(pack) = workflow_pack
        && let Some(role) = packs.get(pack).and_then(|m| m.roles.get(role_name))
    {
        return Some((format!("{pack}/{role_name}"), role));
    }
    for (pack, manifest) in packs {
        if let Some(role) = manifest.roles.get(role_name) {
            return Some((format!("{pack}/{role_name}"), role));
        }
    }
    None
}

/// Reads the transition table (0.7): `then:` to a phase, an end, `ask_human`, or a decision script. An undeclared
/// token returns [`EngineError::Refused`] naming the token. Re-entering a phase increments its round.
pub fn advance(
    workflow: &Workflow,
    name: &str,
    rounds: &BTreeMap<String, u32>,
    ended: &PhaseEnded,
) -> Result<Advance, EngineError> {
    match &ended.outcome {
        PhaseOutcome::Stopped => return Ok(Advance::Stopped),
        PhaseOutcome::Failed {
            cause: PhaseFailure::Budget,
        } => {
            return Ok(Advance::AskHuman {
                cause: AskHumanCause::Budget,
            });
        }
        PhaseOutcome::Failed { .. } | PhaseOutcome::Lost => return Ok(Advance::Failed),
        PhaseOutcome::Ended => {}
    }

    let phase = workflow
        .phases
        .get(&ended.phase)
        .ok_or_else(|| EngineError::Refused {
            message: format!("phase `{}` is not in workflow `{}`", ended.phase, name),
        })?;

    let target: Target = match phase {
        Phase::Human(human) => {
            let token = ended.token.as_deref().ok_or_else(|| EngineError::Refused {
                message: format!("human phase `{}` ended without a chosen token", ended.phase),
            })?;
            human
                .on
                .get(token)
                .cloned()
                .ok_or_else(|| EngineError::Refused {
                    message: format!(
                        "human phase `{}` received undeclared token `{token}`",
                        ended.phase
                    ),
                })?
        }
        _ => match phase.then() {
            Some(Then::Target(t)) => t.clone(),
            Some(Then::Decision(decision)) => {
                let token = ended.token.as_deref().ok_or_else(|| EngineError::Refused {
                    message: format!(
                        "decision phase `{}` ended without a decision token",
                        ended.phase
                    ),
                })?;
                if !decision.tokens.is_empty() && !decision.tokens.iter().any(|t| t == token) {
                    return Err(EngineError::Refused {
                        message: format!(
                            "phase `{}` decision returned undeclared token `{token}`",
                            ended.phase
                        ),
                    });
                }
                decision
                    .on
                    .get(token)
                    .cloned()
                    .ok_or_else(|| EngineError::Refused {
                        message: format!(
                            "phase `{}` decision returned unmapped token `{token}`",
                            ended.phase
                        ),
                    })?
            }
            None => match workflow.phases.next_after(&ended.phase) {
                Some(next) => Target::Name(next.to_string()),
                None => Target::End(EndTarget {
                    end: "done".to_string(),
                }),
            },
        },
    };

    match target {
        Target::End(end) => {
            let outcome = NonEmpty::new(&end.end).map_err(|_| EngineError::Refused {
                message: format!("phase `{}` ended with an empty outcome", ended.phase),
            })?;
            Ok(Advance::Ended { outcome })
        }
        Target::Name(name) if name == ASK_HUMAN => Ok(Advance::AskHuman {
            cause: AskHumanCause::Decision {
                token: ended.token.clone().unwrap_or_else(|| ASK_HUMAN.to_string()),
            },
        }),
        Target::Name(next_phase) => {
            let next_round = rounds.get(&next_phase).copied().unwrap_or(0) + 1;
            Ok(Advance::Phase {
                name: next_phase,
                round: next_round,
            })
        }
    }
}

/// Builds the CEL variables for a lifecycle (`on_start` / `on_end`) `when:` expression, binding `outcome` to the
/// run's outcome string or `null` when absent so `outcome == "closed"` evaluates to `false` without error,
/// `outcome != "closed"` evaluates to `true`, and unrelated expressions like `launch.outcome_mode == "fast"` still
/// evaluate normally.
pub fn lifecycle_when_vars(
    launch: &BTreeMap<String, Value>,
    outcome: Option<&str>,
) -> BTreeMap<String, Value> {
    let mut vars = crate::run_state::when_vars(launch, &[], None);
    vars.insert(
        "outcome".to_string(),
        outcome.map_or(Value::Null, |o| Value::String(o.to_string())),
    );
    vars
}

/// Evaluates a workflow `when:` CEL expression with `diff` scope variables (`diff.linesChanged`, `diff.files`,
/// `diff.paths`, `diff.docsOnly`, `diff.testsOnly`) bound alongside `vars` (ts-0323-pj).
pub fn eval_when_with_diff(
    expr: &str,
    vars: &BTreeMap<String, Value>,
    diff: &DiffScope,
) -> Result<bool, EngineError> {
    let mut merged = vars.clone();
    merged.insert("diff".to_string(), diff.to_cel_value());
    eval_workflow_when(expr, &merged)
}

/// Evaluates a workflow `when:` CEL expression under the vendored `cel` step budget and `catch_unwind`.
pub fn eval_workflow_when(expr: &str, vars: &BTreeMap<String, Value>) -> Result<bool, EngineError> {
    if expr.len() > MAX_CEL_SOURCE_BYTES {
        return Err(EngineError::Refused {
            message: format!(
                "workflow `when:` expression exceeds {MAX_CEL_SOURCE_BYTES} byte limit"
            ),
        });
    }
    let env = Env::stdlib();
    let compiled = catch_unwind(AssertUnwindSafe(|| env.compile(expr)))
        .map_err(|_| EngineError::Refused {
            message: format!("workflow `when:` expression panicked while compiling: `{expr}`"),
        })?
        .map_err(|err| EngineError::Refused {
            message: format!("workflow `when:` expression `{expr}` did not compile: {err}"),
        })?;

    let mut ctx = Context::default();
    for (k, v) in vars {
        ctx.add_variable_from_value(k, json_to_cel(v));
    }

    cel::steps::set_limit(WORKFLOW_CEL_STEP_BUDGET);
    let value = catch_unwind(AssertUnwindSafe(|| compiled.execute(&ctx)))
        .map_err(|_| EngineError::Refused {
            message: format!("workflow `when:` expression panicked while running: `{expr}`"),
        })?
        .map_err(|err| EngineError::Refused {
            message: format!("workflow `when:` expression `{expr}` failed: {err}"),
        })?;
    match value {
        CelValue::Bool(b) => Ok(b),
        other => Err(EngineError::Refused {
            message: format!(
                "workflow `when:` expression `{expr}` evaluated to `{other:?}`, expected bool"
            ),
        }),
    }
}

fn json_to_cel(v: &Value) -> CelValue {
    match v {
        Value::Null => CelValue::Null,
        Value::Bool(b) => CelValue::Bool(*b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                CelValue::Int(i)
            } else if let Some(u) = n.as_u64() {
                CelValue::UInt(u)
            } else {
                CelValue::Float(n.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(s) => CelValue::String(Arc::new(s.clone())),
        Value::Array(items) => CelValue::List(Arc::new(items.iter().map(json_to_cel).collect())),
        Value::Object(map) => {
            let mut m = std::collections::HashMap::new();
            for (k, val) in map {
                m.insert(
                    cel::objects::Key::String(Arc::new(k.clone())),
                    json_to_cel(val),
                );
            }
            CelValue::Map(m.into())
        }
    }
}

/// Whether `path` sits at or below `phase_dir`. An empty `phase_dir` excludes nothing.
fn inside_phase_dir(phase_dir: &str, path: &str) -> bool {
    let normalized_phase_dir = phase_dir.trim_end_matches('/');
    if normalized_phase_dir.is_empty() {
        return false;
    }
    path == normalized_phase_dir
        || path
            .strip_prefix(normalized_phase_dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Every tracked or untracked-but-not-ignored file that changed, appeared, or disappeared between `before` and
/// `after` outside `phase_dir`, in path order.
pub fn changed_paths(
    before: &WorkspaceSnapshot,
    after: &WorkspaceSnapshot,
    phase_dir: &str,
) -> Vec<String> {
    let all_keys: BTreeSet<&str> = before
        .files
        .keys()
        .chain(after.files.keys())
        .map(String::as_str)
        .collect();
    all_keys
        .into_iter()
        .filter(|key| !inside_phase_dir(phase_dir, key))
        .filter(|key| before.files.get(*key) != after.files.get(*key))
        .map(str::to_string)
        .collect()
}

/// Matches a single repo-relative path segment against a glob segment (`*` and `?`).
fn match_segment(pat: &str, seg: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let s: Vec<char> = seg.chars().collect();
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_si = 0usize;
    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_si = si;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_si += 1;
            si = star_si;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Matches a repo-relative path (using `/` separators) against a glob pattern (`*`, `?`, and `**` segments).
pub fn path_glob_matches(pattern: &str, path: &str) -> bool {
    let pat_segs: Vec<&str> = pattern.split('/').filter(|s| !s.is_empty()).collect();
    let path_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_si = 0usize;
    while si < path_segs.len() {
        if pi < pat_segs.len() && pat_segs[pi] == "**" {
            star_pi = Some(pi);
            star_si = si;
            pi += 1;
        } else if pi < pat_segs.len() && match_segment(pat_segs[pi], path_segs[si]) {
            pi += 1;
            si += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_si += 1;
            si = star_si;
        } else {
            return false;
        }
    }
    while pi < pat_segs.len() && pat_segs[pi] == "**" {
        pi += 1;
    }
    pi == pat_segs.len()
}

/// The `readOnly` rule (0.7, 0.9): the head is unchanged, and no tracked or untracked-but-not-ignored file changed
/// outside `phase_dir`. A path under `phase_dir` is not compared: the directory is a scratch place that is usually
/// outside the worktree, so none appears in a snapshot, and one that is inside it is the phase's to write.
pub fn check_read_only(
    before: &WorkspaceSnapshot,
    after: &WorkspaceSnapshot,
    phase_dir: &str,
) -> Result<(), ReadOnlyViolation> {
    if before.head != after.head {
        return Err(ReadOnlyViolation::HeadMoved {
            before: before.head.clone(),
            after: after.head.clone(),
        });
    }
    let changed = changed_paths(before, after, phase_dir);
    if changed.is_empty() {
        Ok(())
    } else {
        Err(ReadOnlyViolation::FilesChanged { paths: changed })
    }
}

/// All `protectedPaths` globs configured with `at: phase-end` across `packs`, sorted and deduplicated.
pub fn protected_phase_end_globs(packs: &BTreeMap<String, PackManifest>) -> Vec<String> {
    let mut globs = BTreeSet::new();
    for manifest in packs.values() {
        if let Some(ProtectedPaths::AtPhaseEnd(protected)) = &manifest.protected_paths {
            for glob in &protected.paths {
                globs.insert(glob.clone());
            }
        }
    }
    globs.into_iter().collect()
}

/// The `protectedPaths` (`at: phase-end`) rule (0.9): no tracked or untracked-but-not-ignored file matching any
/// glob changed outside `phase_dir`. Moving `HEAD` is allowed so mutating phases can commit normally.
pub fn check_protected_paths(
    before: &WorkspaceSnapshot,
    after: &WorkspaceSnapshot,
    phase_dir: &str,
    globs: &[String],
) -> Result<(), Vec<String>> {
    if globs.is_empty() {
        return Ok(());
    }
    let changed: Vec<String> = changed_paths(before, after, phase_dir)
        .into_iter()
        .filter(|path| globs.iter().any(|glob| path_glob_matches(glob, path)))
        .collect();
    if changed.is_empty() {
        Ok(())
    } else {
        Err(changed)
    }
}

/// All `protectedPaths` globs across `packs` (both review-flagged lists and `at: phase-end`), sorted and deduplicated.
pub fn protected_paths_globs(packs: &BTreeMap<String, PackManifest>) -> Vec<String> {
    let mut globs = BTreeSet::new();
    for manifest in packs.values() {
        if let Some(protected) = &manifest.protected_paths {
            for glob in protected.paths() {
                globs.insert(glob.clone());
            }
        }
    }
    globs.into_iter().collect()
}

/// Filters `changed_files` to those matching any glob in `globs`, sorted and deduplicated.
pub fn matching_protected_paths(changed_files: &[String], globs: &[String]) -> Vec<String> {
    if globs.is_empty() {
        return Vec::new();
    }
    let mut matched = BTreeSet::new();
    for path in changed_files {
        if globs.iter().any(|glob| path_glob_matches(glob, path)) {
            matched.insert(path.clone());
        }
    }
    matched.into_iter().collect()
}

/// Filters `files` to those matching any repo-rooted [`ConfigPath`] pattern of the agent tool (0.3), sorted and
/// deduplicated.
pub fn changed_config_paths(files: &[String], config_paths: &[ConfigPath]) -> Vec<String> {
    let mut matched = BTreeSet::new();
    for file in files {
        if config_paths
            .iter()
            .filter(|cp| cp.root == ConfigRoot::Repo)
            .any(|cp| path_glob_matches(&cp.pattern, file))
        {
            matched.insert(file.clone());
        }
    }
    matched.into_iter().collect()
}

/// Which rule matched when an observed branch landed on the line's ref (0.4; revision 22).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandedBy {
    /// The branch's commits are reachable from the line's ref (fast-forward or merge commit).
    Ancestry,
    /// Every commit on the branch has an equivalent patch on the line's ref (rebase or cherry-pick).
    Patch,
    /// The line's ref already holds the branch's changes to the files it touched (squash).
    /// The reaper never removes a workspace on an inferred landing.
    Inferred,
}

impl LandedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            LandedBy::Ancestry => "ancestry",
            LandedBy::Patch => "patch",
            LandedBy::Inferred => "inferred",
        }
    }

    /// Whether the reaper may remove the workspace based on this rule (0.4: never on `inferred`).
    pub fn allows_reap(self) -> bool {
        !matches!(self, LandedBy::Inferred)
    }
}

/// What Collide observed for one workspace or branch against a line's ref (0.4; revision 22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedBranch {
    pub branch: String,
    /// Task key if known; `None` lands no task (the merge is shown for the person to name the task).
    pub task: Option<String>,
    /// Whether the branch landed, and which rule matched.
    pub landed: Option<LandedBy>,
    /// Repo-relative paths changed in the merged range (when `landed.is_some()`).
    pub changed_files: Vec<String>,
    /// Uncommitted (tracked or untracked-but-not-ignored) paths in the workspace.
    pub uncommitted_files: Vec<String>,
    /// Number of commits on the branch not yet on the line's ref.
    pub unlanded_commits: u64,
    /// Human-readable summary of unlanded work size (e.g. `"2 commits, 3 files (+12/-4)"`).
    pub size: String,
}

impl ObservedBranch {
    /// Whether this workspace has commits or uncommitted changes not on the line's ref.
    pub fn has_unlanded_work(&self) -> bool {
        !self.uncommitted_files.is_empty() || (self.landed.is_none() && self.unlanded_commits > 0)
    }
}

/// A task whose work was observed as landed on the line's ref.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandedTask {
    pub task: String,
    pub branch: String,
    pub by: LandedBy,
    /// Protected paths touched by the merged range (empty when clean).
    pub protected_paths: Vec<String>,
}

/// Result of applying `landing: observed` to a run's observed branches (0.4; revision 22).
#[derive(Debug, Clone, PartialEq)]
pub struct ObservedResult {
    /// Tasks that landed, with the branch and rule that matched.
    pub landed_tasks: Vec<LandedTask>,
    /// Merged branches whose task is unknown: no task is landed; the person names the task.
    pub unknown_merges: Vec<ObservedBranch>,
    /// Queue items raised (protected paths touched by a merged range, or unlanded work on a terminal run).
    pub queue_items: Vec<QueueItem>,
}

fn id_slug(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn is_terminal(state: &RunState) -> bool {
    matches!(
        state,
        RunState::Ended { .. } | RunState::Failed { .. } | RunState::Stopped {}
    )
}

fn format_unlanded_line(obs: &ObservedBranch) -> String {
    let mut changes = Vec::new();
    if obs.landed.is_none() && obs.unlanded_commits > 0 {
        let word = if obs.unlanded_commits == 1 {
            "commit"
        } else {
            "commits"
        };
        changes.push(format!("{} unlanded {word}", obs.unlanded_commits));
    }
    if !obs.uncommitted_files.is_empty() {
        let count = obs.uncommitted_files.len();
        let word = if count == 1 { "file" } else { "files" };
        changes.push(format!(
            "{count} uncommitted {word} ({})",
            obs.uncommitted_files.join(", ")
        ));
    }
    let what = changes.join(", ");
    if obs.size.is_empty() {
        format!("{}: {what}", obs.branch)
    } else {
        format!("{}: {what} [{}]", obs.branch, obs.size)
    }
}

/// Applies the `landing: observed` rule to a run's observed branches (0.4; revision 22):
/// - Each landed branch with a known task lands that task, recording which rule matched.
/// - A landed branch with no known task lands no task and is returned in `unknown_merges`.
/// - A merged range that touches any glob in `protected_globs` raises a Queue item (`QueueKind::Acknowledge`).
/// - When `run` is terminal (`ended`, `failed`, or `stopped`) and any workspace still has commits or uncommitted
///   changes not on the line's ref, raises a Queue item (`QueueKind::Conflict`) listing each workspace with its
///   branch, its changes, and its size.
pub fn observe_landing(
    run: &Run,
    branches: &[ObservedBranch],
    protected_globs: &[String],
    since_ms: u64,
) -> ObservedResult {
    let mut landed_tasks = Vec::new();
    let mut unknown_merges = Vec::new();
    let mut queue_items = Vec::new();

    for obs in branches {
        let Some(by) = obs.landed else {
            continue;
        };
        let protected = matching_protected_paths(&obs.changed_files, protected_globs);
        if !protected.is_empty() {
            queue_items.push(QueueItem {
                id: format!("{}-protected-{}", run.id, id_slug(&obs.branch)),
                kind: QueueKind::Acknowledge,
                run: Some(run.id.clone()),
                phase: None,
                task: obs.task.clone(),
                since_ms,
                title: format!(
                    "Merged branch `{}` touched protected paths ({})",
                    obs.branch,
                    by.as_str()
                ),
                permission: None,
                host: None,
                source: None,
                detail: Some(protected.join("\n")),
                status: None,
                untrusted_input: false,
                cache: None,
                reset_ms: None,
                show: Vec::new(),
                tokens: Vec::new(),
                answers: vec![AnswerKind::Acknowledge, AnswerKind::Dismiss],
            });
        }
        match &obs.task {
            Some(task) => landed_tasks.push(LandedTask {
                task: task.clone(),
                branch: obs.branch.clone(),
                by,
                protected_paths: protected,
            }),
            None => unknown_merges.push(obs.clone()),
        }
    }

    if is_terminal(&run.state) {
        let unlanded: Vec<&ObservedBranch> = branches
            .iter()
            .filter(|obs| obs.has_unlanded_work())
            .collect();
        if !unlanded.is_empty() {
            let title = if unlanded.len() == 1 {
                "1 workspace has work that has not landed on the line".to_string()
            } else {
                format!(
                    "{} workspaces have work that has not landed on the line",
                    unlanded.len()
                )
            };
            let detail = unlanded
                .iter()
                .map(|obs| format_unlanded_line(obs))
                .collect::<Vec<_>>()
                .join("\n");
            let task = if run.tasks.len() == 1 {
                Some(run.tasks[0].key.clone())
            } else {
                None
            };
            queue_items.push(QueueItem {
                id: format!("{}-unlanded", run.id),
                kind: QueueKind::Conflict,
                run: Some(run.id.clone()),
                phase: None,
                task,
                since_ms,
                title,
                permission: None,
                host: None,
                source: None,
                detail: Some(detail),
                status: None,
                untrusted_input: false,
                cache: None,
                reset_ms: None,
                show: Vec::new(),
                tokens: Vec::new(),
                answers: vec![
                    AnswerKind::Reprompt,
                    AnswerKind::Accept,
                    AnswerKind::Discard,
                    AnswerKind::Dismiss,
                ],
            });
        }
    }

    ObservedResult {
        landed_tasks,
        unknown_merges,
        queue_items,
    }
}

/// Resolves the effective start location for an agent role (0.4; revision 22):
/// per-board override wins over `role.start`, which wins over the workflow default
/// (`root` when `agentWorktrees: true`, otherwise `workspace`).
pub fn resolve_start(
    workflow: &Workflow,
    role: &Role,
    board_override: Option<&StartAt>,
) -> StartAt {
    if let Some(override_start) = board_override {
        return override_start.clone();
    }
    if let Some(role_start) = &role.start {
        return role_start.clone();
    }
    if workflow.agent_worktrees {
        StartAt::Root
    } else {
        StartAt::Workspace
    }
}

/// Resolves a [`StartAt`] to the working directory path on disk.
pub fn resolve_start_dir(start: &StartAt, line_root: &str, workspace_dir: &str) -> String {
    match start {
        StartAt::Root => line_root.to_string(),
        StartAt::Workspace => workspace_dir.to_string(),
        StartAt::Folder(folder) => {
            let trimmed_root = line_root.trim_end_matches('/');
            format!("{trimmed_root}/{folder}")
        }
    }
}

/// Preview warning emitted when a phase starts at the line root (the person's checkout).
pub fn root_start_warning(phase_name: &str, workflow: &Workflow) -> String {
    if workflow.integrate.is_some() || workflow.agent_worktrees {
        format!(
            "phase `{phase_name}` starts at the line root (the person's checkout) and may merge into its branch there"
        )
    } else {
        format!("phase `{phase_name}` starts at the line root (the person's checkout)")
    }
}

/// Checks every refusal for `start: root` (0.4; revision 22): refused for a `readOnly` role,
/// a sandbox phase, an experiment arm, and an untrusted author's task — including when `root`
/// comes from a per-board override.
#[allow(clippy::too_many_arguments)]
pub fn check_start_refusals(
    phase_name: &str,
    role_name: &str,
    role: &Role,
    effective: &StartAt,
    from_board_override: bool,
    is_sandbox: bool,
    is_experiment: bool,
    tasks: &[CachedTask],
) -> Vec<String> {
    if *effective != StartAt::Root {
        return Vec::new();
    }
    let source = if from_board_override {
        " (from per-board override)"
    } else {
        ""
    };
    let mut refusals = Vec::new();
    if role.read_only {
        refusals.push(format!(
            "phase `{phase_name}`: `start: root`{source} is refused for `readOnly` role `{role_name}`"
        ));
    }
    if is_sandbox {
        refusals.push(format!(
            "phase `{phase_name}`: `start: root`{source} is refused for a sandbox phase"
        ));
    }
    if is_experiment {
        refusals.push(format!(
            "phase `{phase_name}`: `start: root`{source} is refused for an experiment arm"
        ));
    }
    for cached in tasks {
        if cached.provenance.trust == TrustLevel::Untrusted {
            refusals.push(format!(
                "phase `{phase_name}`: `start: root`{source} is refused for task `{}` from an untrusted author",
                cached.task.key
            ));
        }
    }
    refusals
}

fn normalize_lexical_path(path: &str) -> String {
    let is_abs = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if let Some(last) = parts.last() {
                    if *last != ".." {
                        parts.pop();
                    } else if !is_abs {
                        parts.push("..");
                    }
                } else if !is_abs {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    if is_abs {
        if parts.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", parts.join("/"))
        }
    } else {
        parts.join("/")
    }
}

fn resolve_against_root(raw: &str, norm_root: &str) -> String {
    if raw.starts_with('/') {
        normalize_lexical_path(raw)
    } else {
        let trimmed = norm_root.trim_end_matches('/');
        normalize_lexical_path(&format!("{trimmed}/{raw}"))
    }
}

fn is_path_under(path: &str, dir: &str) -> bool {
    if dir == "/" {
        return path.starts_with('/');
    }
    path == dir
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn edit_paths_from_input(input: &Value) -> Vec<String> {
    let Some(obj) = input.as_object() else {
        return Vec::new();
    };
    const KEYS: [&str; 9] = [
        "file_path",
        "path",
        "notebook_path",
        "source",
        "destination",
        "old_path",
        "new_path",
        "from",
        "to",
    ];
    let mut paths = Vec::new();
    for key in KEYS {
        if let Some(val) = obj.get(key).and_then(Value::as_str)
            && !val.trim().is_empty()
            && !paths.iter().any(|existing| existing == val)
        {
            paths.push(val.to_string());
        }
    }
    paths
}

/// Checks whether an agent event is a file-edit tool call (`edit`, `delete`, or `move`) targeting
/// a path inside `root_dir` outside every directory in `worktrees` (0.4; revision 22).
/// Relative paths are resolved against `root_dir`. Writes made through shell commands escape this flag.
pub fn flag_root_file_edit(
    event: &AgentEvent,
    root_dir: &str,
    worktrees: &[String],
) -> Vec<RootEditFlag> {
    let AgentEvent::ToolCall {
        id,
        tool,
        kind,
        input: Some(input),
    } = event
    else {
        return Vec::new();
    };
    if !matches!(kind, ToolKind::Edit | ToolKind::Delete | ToolKind::Move) {
        return Vec::new();
    }
    let norm_root = normalize_lexical_path(root_dir);
    let norm_worktrees: Vec<String> = worktrees
        .iter()
        .map(|wt| normalize_lexical_path(wt))
        .collect();
    let mut flags = Vec::new();
    for raw_path in edit_paths_from_input(input) {
        let resolved = resolve_against_root(&raw_path, &norm_root);
        if is_path_under(&resolved, &norm_root)
            && !norm_worktrees.iter().any(|wt| is_path_under(&resolved, wt))
        {
            flags.push(RootEditFlag {
                tool_call_id: id.clone(),
                tool: tool.clone(),
                path: resolved.clone(),
                message: format!("phase at root edited `{resolved}` outside its worktrees"),
            });
        }
    }
    flags
}
