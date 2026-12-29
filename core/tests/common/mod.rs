//! A run, and its event log in memory, for the tests of side-effect steps.

use collide_core::change::{Actor, ActorKind};
use collide_core::domain::{Run, RunTask};
use collide_core::events::{Event, EventBody};
use collide_core::resolve::{ImplementationRef, ResolvedImplementations};
use collide_core::state::RunState;
use collide_core::steps::StepLog;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct MemoryLog {
    pub bodies: Mutex<Vec<EventBody>>,
    /// Appending an outcome fails, which leaves the log as a kill between a step and its outcome does.
    pub lose_outcomes: bool,
}

impl StepLog for MemoryLog {
    fn events(&self) -> Result<Vec<Event>, String> {
        Ok(self
            .bodies
            .lock()
            .unwrap()
            .iter()
            .zip(1..)
            .map(|(body, seq)| Event {
                seq,
                wall_ms: seq,
                actor: Actor {
                    kind: ActorKind::Workflow,
                    run: None,
                    phase: None,
                },
                experiment: None,
                body: body.clone(),
            })
            .collect())
    }

    fn append(&self, body: EventBody) -> Result<(), String> {
        if self.lose_outcomes && matches!(body, EventBody::StepOutcome { .. }) {
            return Err("killed".to_string());
        }
        self.bodies.lock().unwrap().push(body);
        Ok(())
    }
}

/// A running run of one task, `fake:fake-0001`, with no integrate.
#[allow(dead_code)]
pub fn a_run() -> Run {
    Run {
        id: "run-1".to_string(),
        tasks: vec![RunTask {
            key: "fake:fake-0001".to_string(),
            path: None,
            status: "todo".to_string(),
        }],
        line: "main".to_string(),
        snapshot_commit: String::new(),
        workflow: "collide/quick".to_string(),
        launch: BTreeMap::new(),
        workspace: None,
        implementations: ResolvedImplementations {
            workspace: ImplementationRef::Builtin,
            integrate: None,
        },
        chain_base: None,
        rounds: BTreeMap::new(),
        state: RunState::Running {},
        fingerprint: BTreeMap::new(),
        annotations: Vec::new(),
        experiment: None,
    }
}
