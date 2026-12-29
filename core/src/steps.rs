//! Running a side-effect step so that a crash never repeats it blind (0.5; R5): a provider `apply`, a push, an
//! `integrate`. An intent is written before the step and an outcome after it. A step found with an intent and no
//! outcome has its world checked first ([`settle`]), and runs again only when the check is sure it did not happen.
//!
//! Zero IO: the log ([`StepLog`]) and the step's target ([`StepTarget`]) are the caller's.

use crate::events::{Event, EventBody, StepKind, StepResult};
use crate::run_rules::{Finding, OutcomeUnknown, Settled, recover, settle};

/// Why [`StepTarget::perform`] did not succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerformError {
    /// The target answered that it did nothing.
    Refused(String),
    /// The call failed and may have taken effect (the target died, or did not answer).
    Unsure(String),
    /// The call did its part, and the change waits at `url` (an `integrate` of a pull request). Ask again later.
    Pending { url: String, head: String },
}

/// What one step does, and how to tell whether it is done.
pub trait StepTarget {
    /// Looks at the world, with no effect.
    fn check(&self) -> Finding;
    /// Does the step. `Ok` carries the outcome's detail, such as the merge commit.
    fn perform(&self) -> Result<String, PerformError>;
}

/// One run's event log, as far as its steps need it.
pub trait StepLog {
    /// The run's events in log order.
    fn events(&self) -> Result<Vec<Event>, String>;
    /// Appends an event, and returns only once it is durable.
    fn append(&self, body: EventBody) -> Result<(), String>;
}

/// What a step came to.
#[derive(Debug, Clone, PartialEq)]
pub enum StepRun {
    Succeeded {
        detail: String,
    },
    Failed {
        message: String,
    },
    Pending {
        url: String,
        head: String,
    },
    /// Nothing is repeated: the run waits in the Queue for a person. The intent stays open.
    OutcomeUnknown(OutcomeUnknown),
}

/// Runs the step named `step` once. `step` is the same on every attempt of one step, and differs between steps of a
/// run. A step the log shows as succeeded is not run again. `action` says what it will do.
///
/// An `integrate` whose change is already at the target is a success with no merge, open intent or not. Another kind
/// is checked only when an intent is open, because an op may do more than the check can see.
///
/// An error means the log could not be read or written. When the intent could not be written nothing was done, and
/// when the outcome could not be, the intent stays open for the next attempt to check.
pub fn run_step(
    log: &dyn StepLog,
    step: &str,
    kind: StepKind,
    action: &str,
    target: &dyn StepTarget,
) -> Result<StepRun, String> {
    let events = log.events()?;
    let last = events.iter().rev().find_map(|event| match &event.body {
        EventBody::StepOutcome {
            step: s,
            kind: k,
            result,
            detail,
        } if s == step && *k == kind => Some(Some((*result, detail.clone()))),
        EventBody::StepIntent {
            step: s, kind: k, ..
        } if s == step && *k == kind => Some(None),
        _ => None,
    });
    if let Some(Some((StepResult::Succeeded, detail))) = last {
        return Ok(StepRun::Succeeded { detail });
    }
    let open = recover(&events)
        .into_iter()
        .find(|check| check.step == step && check.kind == kind);
    let intent = || EventBody::StepIntent {
        step: step.to_string(),
        kind,
        action: action.to_string(),
    };
    let outcome = |result, detail| EventBody::StepOutcome {
        step: step.to_string(),
        kind,
        result,
        detail,
    };
    if let Some(check) = open {
        match settle(&check, target.check()) {
            Settled::Succeeded { outcome } => {
                let detail = match outcome.as_ref() {
                    EventBody::StepOutcome { detail, .. } => detail.clone(),
                    _ => String::new(),
                };
                log.append(*outcome)?;
                return Ok(StepRun::Succeeded { detail });
            }
            Settled::RunStep => {}
            Settled::OutcomeUnknown(unknown) => return Ok(StepRun::OutcomeUnknown(unknown)),
        }
    } else if kind == StepKind::Integrate
        && let Finding::Done { detail } = target.check()
    {
        log.append(intent())?;
        log.append(outcome(StepResult::Succeeded, detail.clone()))?;
        return Ok(StepRun::Succeeded { detail });
    }

    log.append(intent())?;
    let failed = |message: String| {
        log.append(outcome(StepResult::Failed, message.clone()))?;
        Ok(StepRun::Failed { message })
    };
    let succeeded = |detail: String| {
        log.append(outcome(StepResult::Succeeded, detail.clone()))?;
        Ok(StepRun::Succeeded { detail })
    };
    match target.perform() {
        Ok(detail) => succeeded(detail),
        Err(PerformError::Refused(message)) => failed(message),
        Err(PerformError::Pending { url, head }) => {
            log.append(EventBody::StepPending {
                step: step.to_string(),
                kind,
                url: url.clone(),
                head: head.clone(),
            })?;
            Ok(StepRun::Pending { url, head })
        }
        Err(PerformError::Unsure(message)) => match target.check() {
            Finding::Done { detail } => succeeded(detail),
            Finding::NotDone => failed(message),
            Finding::Inconclusive { reason } => Ok(StepRun::OutcomeUnknown(OutcomeUnknown {
                step: step.to_string(),
                kind,
                action: action.to_string(),
                reason: format!("{message}; {reason}"),
            })),
        },
    }
}
