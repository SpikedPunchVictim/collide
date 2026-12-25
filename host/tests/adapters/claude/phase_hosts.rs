//! A host the run wants, across the phases of one run (ts-0253-et; 0.3, Allow for this run is per host and per role):
//! the phases run fake Claude under the real shim and the daemon's phases, with the role of each phase given by the
//! test (`DaemonOptions::host_facts`), because a quick run has the one phase and one role. What is checked: a held
//! allow answers the next phase of the same role with no card, another role asks again, Revoke makes the next phase
//! ask, an allow for the phase only holds nothing, and the next run has no allow.
//!
//! Each test has a daemon of its own under a temp root, an environment cleared and set to it, and a guard that stops
//! the shims and children the test started.

use super::common::procs::Guarded;
use super::common::{TempRoot, kill_child_of, signal_if_same, wait_until};
use super::fake::fake_claude_script;
use super::host_allows::{HOST, OTHER, allowed, asks, denied, stream_named};
use collide_core::adapter::AgentSession;
use collide_core::agent::SessionStart;
use collide_core::change::ActorKind;
use collide_core::events::{EventBody, GuardLayer, GuardScope, GuardVerdict};
use collide_core::owner::{HostReply, QueueItem, QueueKind};
use collide_core::state::PhaseState;
use collide_host::adapters::claude::session::ClaudeSession;
use collide_host::agent_feed::AgentFeed;
use collide_host::base_env::CaptureOptions;
use collide_host::daemon::{Daemon, DaemonOptions, DaemonPaths};
use collide_host::held_hosts::HeldHost;
use collide_host::phases::{HostFacts, PhaseKey, PhaseSpec};
use collide_host::shim::ChildStdio;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);
const BUILDER: &str = "collide/builder";
const REVIEWER: &str = "collide/reviewer";

/// A run name no other process on the machine carries: a stop finds processes by their run id.
fn unique_run(name: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "test-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    )
}

/// Stops what a test started: each tracked shim by pid and start time, and each phase's child by `child.json`.
struct Cleanup {
    dirs: Vec<PathBuf>,
    shims: Vec<(u32, u64)>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for (pid, started) in &self.shims {
            signal_if_same(*pid, *started, collide_host::os::process::SIGCONT);
            signal_if_same(*pid, *started, collide_host::os::process::SIGKILL);
        }
        for dir in &self.dirs {
            kill_child_of(dir);
        }
    }
}

struct Rig {
    root: TempRoot,
    // Declared before `daemon` so the shims are stopped last, after the daemon is gone.
    cleanup: Cleanup,
    daemon: Daemon,
}

/// The role of a phase: a phase named `review...` runs the reviewer, every other the builder.
fn role_of(key: &PhaseKey) -> String {
    if key.phase.starts_with("review") {
        REVIEWER.to_string()
    } else {
        BUILDER.to_string()
    }
}

impl Rig {
    fn new() -> Rig {
        let root = TempRoot::new();
        let paths = DaemonPaths::under(root.path());
        let shell = root
            .script("fake-shell", "#!/bin/sh\neval \"$4\"\n")
            .to_str()
            .unwrap()
            .to_string();
        let mut options = DaemonOptions::new(paths.clone(), shell, Box::new(std::io::sink()));
        options.process_tree = super::common::test_process_tree();
        options.capture = CaptureOptions {
            timeout: Duration::from_secs(10),
            cap_bytes: 1024 * 1024,
            fallback: BTreeMap::from([(
                "PATH".to_string(),
                super::common::SYSTEM_PATH.to_string(),
            )]),
        };
        options.shim_exe = Some(PathBuf::from(env!("CARGO_BIN_EXE_collide")));
        options.processes = Arc::new(Guarded::under(paths.runs_dir, Vec::new()));
        options.host_facts = Some(Arc::new(|key: &PhaseKey| HostFacts {
            role: role_of(key),
            git_hosts: Vec::new(),
        }));
        let daemon = Daemon::start(options).expect("the daemon starts");
        Rig {
            root,
            cleanup: Cleanup {
                dirs: Vec::new(),
                shims: Vec::new(),
            },
            daemon,
        }
    }

    /// Starts the phase `phase` of `run` on fake Claude playing `steps`, and sends its first turn.
    fn start(&mut self, run: &str, phase: &str, steps: &[serde_json::Value]) -> PhaseKey {
        let key = PhaseKey::new(run, phase).expect("a good name");
        let recording = stream_named(&self.root, &format!("{run}-{phase}.jsonl"), steps);
        let dir = DaemonPaths::under(self.root.path())
            .runs_dir
            .join(run)
            .join(phase);
        let session = ClaudeSession::new(SessionStart::Assign {
            uuid: "7c1b0e52-9f3a-4d2e-8b61-0a5d3c9e4f17".into(),
        });
        let session: Box<dyn AgentSession + Send> = Box::new(session);
        let feed = AgentFeed::new(session, &dir).close_after_turn();
        let spec = PhaseSpec {
            program: super::common::python().into(),
            args: vec![
                fake_claude_script().display().to_string(),
                recording.display().to_string(),
            ],
            env: BTreeMap::from([
                ("PATH".to_string(), super::common::SYSTEM_PATH.to_string()),
                ("HOME".to_string(), self.root.path().display().to_string()),
                (
                    "COLLIDE_DAEMON_ROOT".to_string(),
                    self.root.path().display().to_string(),
                ),
            ]),
            cwd: self.root.path().to_path_buf(),
            stdio: ChildStdio::Pipes,
        };
        let phases = self.daemon.phases();
        phases
            .start_agent_phase(&key, &spec, feed)
            .expect("the phase starts");
        self.cleanup.dirs.push(dir);
        let mut pid = None;
        wait_until("the shim's pid is known", PATIENCE, || {
            pid = phases.shim_pid(&key);
            pid.is_some()
        });
        if let Some(started) = collide_host::sysproc::start_time_us(pid.unwrap()) {
            self.cleanup.shims.push((pid.unwrap(), started));
        }
        phases.send_turn(&key, "go").expect("the turn is sent");
        key
    }

    fn wait_ended(&self, key: &PhaseKey) {
        let phases = self.daemon.phases();
        wait_until("the phase ends", PATIENCE, || {
            phases
                .state(key)
                .is_some_and(|state| matches!(state, PhaseState::Ended {}))
        });
    }

    fn host_item(&self, run: &str, host: &str) -> QueueItem {
        let mut found = None;
        wait_until("the host request is in the Queue", PATIENCE, || {
            found = self.daemon.queue_items(Some(run)).into_iter().find(|item| {
                item.kind == QueueKind::NetworkHost
                    && item.host.as_ref().is_some_and(|ask| ask.host == host)
            });
            found.is_some()
        });
        found.unwrap()
    }

    fn host_items(&self, run: &str) -> usize {
        self.daemon
            .queue_items(Some(run))
            .iter()
            .filter(|item| item.kind == QueueKind::NetworkHost)
            .count()
    }

    fn answer(&self, key: &PhaseKey, item: &QueueItem, reply: HostReply) {
        let request = item.permission.as_ref().expect("the request").id.clone();
        self.daemon
            .phases()
            .answer_host(key, &request, reply)
            .expect("the answer is taken");
    }

    /// The `(phase, layer, verdict, scope)` of each decision of `run` that names a host.
    fn host_decisions(&self, run: &str) -> Vec<(String, GuardLayer, GuardVerdict, GuardScope)> {
        self.daemon
            .events_since(0)
            .unwrap()
            .into_iter()
            .filter_map(|event| match event.body {
                EventBody::GuardDecision {
                    run: of,
                    phase,
                    layer,
                    verdict,
                    scope,
                    host: Some(_),
                    ..
                } if of == run => Some((phase, layer, verdict, scope)),
                _ => None,
            })
            .collect()
    }

    fn held(&self, run: &str) -> Vec<HeldHost> {
        self.daemon.phases().held_hosts(run)
    }
}

/// A phase that asks for `host`, and is allowed.
fn wants(host: &str) -> Vec<serde_json::Value> {
    vec![asks("req-01", "toolu_01", host), allowed("req-01", host)]
}

/// A phase that asks for `host`, and is denied.
fn wants_and_is_refused(host: &str) -> Vec<serde_json::Value> {
    vec![asks("req-01", "toolu_01", host), denied("req-01", "No.")]
}

/// Phase `first` of `run` asks for `HOST`, and a person allows it for the run.
fn allowed_by_first(rig: &mut Rig, run: &str, first: &str) {
    let key = rig.start(run, first, &wants(HOST));
    let item = rig.host_item(run, HOST);
    rig.answer(&key, &item, HostReply::AllowRun {});
    rig.wait_ended(&key);
}

#[test]
fn the_next_phase_of_the_same_role_is_answered_with_no_card_and_a_run_decision_from_the_harness() {
    let mut rig = Rig::new();
    let run = unique_run("same-role");
    allowed_by_first(&mut rig, &run, "build-1");
    assert_eq!(
        rig.held(&run),
        [HeldHost {
            host: HOST.into(),
            role: BUILDER.into()
        }]
    );

    let second = rig.start(&run, "build-2", &wants(HOST));
    rig.wait_ended(&second);
    assert_eq!(rig.host_items(&run), 0, "no card for the held host");
    let decisions = rig.host_decisions(&run);
    assert_eq!(decisions.len(), 2);
    assert_eq!(
        decisions[1],
        (
            "build-2".to_string(),
            GuardLayer::Harness,
            GuardVerdict::Allow,
            GuardScope::Run
        )
    );
    let by_daemon = rig.daemon.events_since(0).unwrap().into_iter().any(|event| {
        matches!(event.body, EventBody::PermissionAnswered { ref phase, .. } if phase == "build-2")
            && event.actor.kind == ActorKind::Workflow
    });
    assert!(by_daemon, "the daemon answered, not a person");
}

#[test]
fn another_host_asks_in_the_next_phase_of_the_same_role() {
    let mut rig = Rig::new();
    let run = unique_run("other-host");
    allowed_by_first(&mut rig, &run, "build-1");
    let second = rig.start(&run, "build-2", &wants_and_is_refused(OTHER));
    let item = rig.host_item(&run, OTHER);
    rig.answer(
        &second,
        &item,
        HostReply::Deny {
            message: Some("No.".into()),
        },
    );
    rig.wait_ended(&second);
}

#[test]
fn another_role_asks_again_for_a_host_the_builder_holds() {
    let mut rig = Rig::new();
    let run = unique_run("other-role");
    allowed_by_first(&mut rig, &run, "build-1");
    let reviewer = rig.start(&run, "review-1", &wants_and_is_refused(HOST));
    let item = rig.host_item(&run, HOST);
    assert_eq!(item.host.as_ref().unwrap().role, REVIEWER);
    rig.answer(
        &reviewer,
        &item,
        HostReply::Deny {
            message: Some("No.".into()),
        },
    );
    rig.wait_ended(&reviewer);
    assert_eq!(
        rig.held(&run),
        [HeldHost {
            host: HOST.into(),
            role: BUILDER.into()
        }],
        "the builder's allow is as it was"
    );
}

#[test]
fn after_a_revoke_the_next_phase_asks_again() {
    let mut rig = Rig::new();
    let run = unique_run("revoked");
    allowed_by_first(&mut rig, &run, "build-1");
    rig.daemon
        .phases()
        .revoke_host(&run, HOST)
        .expect("the host was held");
    assert_eq!(rig.held(&run), []);

    let second = rig.start(&run, "build-2", &wants_and_is_refused(HOST));
    let item = rig.host_item(&run, HOST);
    assert_eq!(item.phase.as_deref(), Some("build-2"));
    rig.answer(
        &second,
        &item,
        HostReply::Deny {
            message: Some("No.".into()),
        },
    );
    rig.wait_ended(&second);
}

#[test]
fn an_allow_for_the_phase_only_holds_nothing_so_the_next_phase_asks() {
    let mut rig = Rig::new();
    let run = unique_run("phase-only");
    let first = rig.start(&run, "build-1", &wants("github.com"));
    let item = rig.host_item(&run, "github.com");
    rig.answer(&first, &item, HostReply::AllowPhase {});
    rig.wait_ended(&first);
    assert_eq!(rig.held(&run), []);

    let second = rig.start(&run, "build-2", &wants_and_is_refused("github.com"));
    let again = rig.host_item(&run, "github.com");
    assert_eq!(again.phase.as_deref(), Some("build-2"));
    rig.answer(
        &second,
        &again,
        HostReply::Deny {
            message: Some("No.".into()),
        },
    );
    rig.wait_ended(&second);
}

#[test]
fn the_next_run_starts_with_none() {
    let mut rig = Rig::new();
    let first = unique_run("first");
    allowed_by_first(&mut rig, &first, "build-1");
    let next = unique_run("next");
    let key = rig.start(&next, "build-1", &wants_and_is_refused(HOST));
    let item = rig.host_item(&next, HOST);
    rig.answer(
        &key,
        &item,
        HostReply::Deny {
            message: Some("No.".into()),
        },
    );
    rig.wait_ended(&key);
    assert_eq!(rig.held(&next), []);
    assert_eq!(rig.held(&first).len(), 1, "the first run keeps its own");
}
