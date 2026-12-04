//! The hosts a person allowed for a run, as the daemon holds them (ts-0253-et; 0.3, Allow for this run is per host).
//!
//! The table is a view over the event log. Its one input is the run's `guard.decision` events that name a host with
//! scope `run`: a person's allow holds the host for the role of the phase that got it, and a deny (a Revoke) ends the
//! hold. The daemon's own allow of a host it already holds (layer `harness`) holds nothing: it can be written after a
//! Revoke that raced it, and reading it as a hold would bring the host back at the next start. A
//! `run.transition` to a state the run does not leave drops everything the run held. [`HeldHosts::apply`] reads one
//! event, so the daemon rebuilds the table at its start by reading the log in order, as it rebuilds the Queue and the
//! run's state. Nothing here is written to a file Claude reads: Collide holds the allow, not the agent.

use collide_core::events::{EventBody, GuardLayer, GuardScope, GuardVerdict};
use collide_core::state::RunState;
use std::collections::{BTreeMap, HashMap};

/// One held allow: a host and the role whose phases may reach it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct HeldHost {
    pub host: String,
    pub role: String,
}

/// The phase that got one allow, and when it was given (the event's time, in milliseconds since the epoch).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Allow {
    phase: String,
    since_ms: u64,
}

/// The held allows of every run. The key is the run, so the next run starts with none.
#[derive(Debug, Default)]
pub struct HeldHosts {
    /// Run, then host, then role, with the allow.
    by_run: HashMap<String, BTreeMap<String, BTreeMap<String, Allow>>>,
}

impl HeldHosts {
    /// Holds `host` for `role` in `run`, got in `phase` at `since_ms`.
    pub fn hold(&mut self, run: &str, host: &str, role: &str, phase: &str, since_ms: u64) {
        self.by_run
            .entry(run.to_string())
            .or_default()
            .entry(host.to_string())
            .or_default()
            .insert(
                role.to_string(),
                Allow {
                    phase: phase.to_string(),
                    since_ms,
                },
            );
    }

    /// Whether `run` holds `host` for `role`. Another role, another host and another run do not.
    pub fn is_held(&self, run: &str, host: &str, role: &str) -> bool {
        self.by_run
            .get(run)
            .and_then(|hosts| hosts.get(host))
            .is_some_and(|roles| roles.contains_key(role))
    }

    /// The phase that got the allow of `host` in `run`, or `None` when it holds none. Another role's allow of the same
    /// host is another entry; this gives the first.
    pub fn phase_of(&self, run: &str, host: &str) -> Option<String> {
        let allow = self.by_run.get(run)?.get(host)?.values().next()?;
        Some(allow.phase.clone())
    }

    /// Ends the hold of `host` for `role` in `run` and no other.
    pub fn release(&mut self, run: &str, host: &str, role: &str) {
        let Some(hosts) = self.by_run.get_mut(run) else {
            return;
        };
        if let Some(roles) = hosts.get_mut(host) {
            roles.remove(role);
            if roles.is_empty() {
                hosts.remove(host);
            }
        }
        if hosts.is_empty() {
            self.by_run.remove(run);
        }
    }

    /// Ends every hold of `host` in `run`, whatever the role. The phase of the allow that was held, or `None` when
    /// there was none.
    pub fn revoke(&mut self, run: &str, host: &str) -> Option<String> {
        let hosts = self.by_run.get_mut(run)?;
        let roles = hosts.remove(host)?;
        if hosts.is_empty() {
            self.by_run.remove(run);
        }
        roles.into_values().next().map(|allow| allow.phase)
    }

    /// Drops everything `run` held.
    pub fn drop_run(&mut self, run: &str) {
        self.by_run.remove(run);
    }

    /// What `run` holds, by host and then role.
    pub fn of_run(&self, run: &str) -> Vec<HeldHost> {
        self.of_run_since(run)
            .into_iter()
            .map(|(held, _since_ms)| held)
            .collect()
    }

    /// What `run` holds, by host and then role, each with the time its allow was given.
    pub fn of_run_since(&self, run: &str) -> Vec<(HeldHost, u64)> {
        self.by_run
            .get(run)
            .into_iter()
            .flatten()
            .flat_map(|(host, roles)| {
                roles.iter().map(|(role, allow)| {
                    let held = HeldHost {
                        host: host.clone(),
                        role: role.clone(),
                    };
                    (held, allow.since_ms)
                })
            })
            .collect()
    }

    /// Reads one event of the log, in order, which was written at `wall_ms`. `role_of` gives the role of a phase of a
    /// run. A decision that names a host
    /// with scope `run` holds it (a person's allow) or ends it (deny); a run that reached a final state loses what it
    /// held. No other event changes the table.
    pub fn apply(
        &mut self,
        body: &EventBody,
        wall_ms: u64,
        role_of: &dyn Fn(&str, &str) -> String,
    ) {
        match body {
            EventBody::GuardDecision {
                run,
                phase,
                layer,
                verdict,
                scope: GuardScope::Run,
                host: Some(host),
                ..
            } => match verdict {
                GuardVerdict::Allow if *layer == GuardLayer::Person => {
                    self.hold(run, host, &role_of(run, phase), phase, wall_ms)
                }
                GuardVerdict::Allow => {}
                GuardVerdict::Deny => {
                    self.revoke(run, host);
                }
            },
            EventBody::RunTransition { run, to, .. } if is_over(to) => self.drop_run(run),
            _ => {}
        }
    }
}

/// A state a run does not come back from: a finished, a failed and a stopped run.
pub fn is_over(state: &RunState) -> bool {
    matches!(
        state,
        RunState::Ended { .. } | RunState::Failed {} | RunState::Stopped {}
    )
}
