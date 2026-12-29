//! The workflow engine (0.7, 0.4; Stage 8): executes the transition table of a workflow against its collaborators
//! ([`AgentAdapter`], [`HookRunner`], [`TaskProvider`]) with zero IO, so tests drive full workflows (`collide/quick`,
//! `collide/review`, fixture review loops and PR-CI loops) with fakes, and the daemon drives real runs through the
//! same engine.

use crate::adapter::{AgentAdapter, PhaseFailure, PhaseOutcome, refuse_unmet_capabilities};
use crate::agent::ModelRef;
use crate::domain::{AskHumanCause, CachedTask, PhaseRun, Run, RunTask};
use crate::events::{Event, EventBody, StepKind};
use crate::hook::HookStatus;
use crate::item::{Category, OpDecl};
use crate::non_empty::NonEmpty;
use crate::pack::{PackManifest, Role};
use crate::ports::{HookRequest, HookRunError, HookRunner, ProviderError, TaskProvider};
use crate::provider::{ApplyParams, ApplyResult, GetParams, InitializeResult};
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
use serde::Deserialize;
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
}

/// What the run preview shows before anything starts (0.4, 0.11): the implementations a run will use and the model
/// each role's alias resolved to.
#[derive(Debug, Clone, PartialEq)]
pub struct RunPreview {
    pub implementations: ResolvedImplementations,
    /// Role name (`pack/role`) to the model it runs on.
    pub models: BTreeMap<String, ModelRef>,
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
#[derive(Debug, Clone, PartialEq, Eq)]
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

        // Check `accepts`: sources and required fields per task.
        if let Some(accepts) = &workflow.accepts {
            for cached in &request.tasks {
                if !accepts.sources.is_empty() && !accepts.sources.contains(&cached.source) {
                    errors.push(EngineError::Refused {
                        message: format!(
                            "workflow `{}` does not accept task `{}` from source `{}`",
                            request.workflow, cached.task.id, cached.source
                        ),
                    });
                }
                for field in &accepts.fields {
                    let has_field = cached.task.template_fields.contains_key(field)
                        || cached.task.fields.contains_key(field);
                    if !has_field {
                        errors.push(EngineError::Refused {
                            message: format!(
                                "workflow `{}` requires field `{field}`, which task `{}` lacks",
                                request.workflow, cached.task.id
                            ),
                        });
                    }
                }
            }
        }

        // Check roles, adapters, capabilities, and collect model refs.
        let workflow_pack = request.workflow.split_once('/').map(|(p, _)| p);
        let mut models = BTreeMap::new();
        for (_phase_name, phase) in workflow.phases.iter() {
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
        // Nothing keeps hook outputs yet, so `state` is empty here.
        let mut vars = crate::run_state::when_vars(&run.launch, &[], None);
        if let Some(o) = outcome {
            vars.insert("outcome".to_string(), Value::String(o.to_string()));
        }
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
        experiment: None,
    }
}

fn lookup_role<'a>(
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
    let normalized_phase_dir = phase_dir.trim_end_matches('/');
    let inside_phase_dir = |path: &str| -> bool {
        if normalized_phase_dir.is_empty() {
            return false;
        }
        path == normalized_phase_dir
            || path
                .strip_prefix(normalized_phase_dir)
                .is_some_and(|rest| rest.starts_with('/'))
    };

    let all_keys: BTreeSet<&str> = before
        .files
        .keys()
        .chain(after.files.keys())
        .map(String::as_str)
        .collect();
    let mut changed = Vec::new();
    for key in all_keys {
        if inside_phase_dir(key) {
            continue;
        }
        if before.files.get(key) != after.files.get(key) {
            changed.push(key.to_string());
        }
    }
    if changed.is_empty() {
        Ok(())
    } else {
        Err(ReadOnlyViolation::FilesChanged { paths: changed })
    }
}
