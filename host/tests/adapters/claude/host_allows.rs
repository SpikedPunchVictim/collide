//! A host the run wants, through the daemon (ts-0253-et; 0.3, Allow for this run is per host; 0.11, the "network
//! host" row): Claude's sandbox asks for a host, the request is a Queue item of its own kind with two answers, an
//! allow for the run is held as a decision event and rebuilt after a restart, a git host is allowed for the phase
//! only, Revoke ends a held allow, and a run with no person present refuses the request with the rule's message.
//!
//! Fake Claude plays each stream; each test has a daemon of its own under a temp root. The phases of one run that run
//! one after the other are `phase_hosts.rs`'s: a quick run has the one phase.

use super::common::TempRoot;
use super::file_run::Fixture;
use super::file_run::Setup;
use super::pause::{said_line, written};
use super::quick_run::{
    answer, call, quick_in, record_of, rpc_error, start, start_params, started, wait_ended,
    wait_item,
};
use collide_core::agent::PermissionReply;
use collide_core::change::ActorKind;
use collide_core::events::{
    Event, EventBody, GuardLayer, GuardScope, GuardVerdict, PermissionAnswer,
};
use collide_core::owner::{
    AnswerKind, HeldHostRecord, HostAsk, HostReply, QueueAnswer, QueueAnswerParams,
    QueueAnswerResult, QueueItem, QueueKind, RunRevokeHostParams, RunRevokeHostResult,
    RunStartResult,
};
use collide_core::presence::Presence;
use collide_host::held_hosts::HeldHost;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) const HOST: &str = "registry.distinctive.example";
pub(super) const OTHER: &str = "cdn.distinctive.example";
const BUILDER: &str = "collide/builder";
const SESSION: &str = "7c1b0e52-9f3a-4d2e-8b61-0a5d3c9e4f17";

// ---- the streams -------------------------------------------------------------------------------------------------

/// Claude's sandbox asking about `host` (S15 P4: the tool is `SandboxNetworkAccess` and the input is `{host}`).
pub(super) fn asks(request: &str, call: &str, host: &str) -> Value {
    json!({"say": {"type": "control_request", "request_id": request, "request": {
        "subtype": "can_use_tool", "tool_name": "SandboxNetworkAccess", "display_name": "SandboxNetworkAccess",
        "input": {"host": host}, "description": "Network access", "tool_use_id": call}}})
}

fn expects(request: &str, response: Value) -> Value {
    json!({"expect": {"type": "control_response", "response": {
        "subtype": "success", "request_id": request, "response": response}}})
}

pub(super) fn allowed(request: &str, host: &str) -> Value {
    expects(
        request,
        json!({"behavior": "allow", "updatedInput": {"host": host}}),
    )
}

pub(super) fn denied(request: &str, message: &str) -> Value {
    expects(request, json!({"behavior": "deny", "message": message}))
}

fn assistant_text(text: &str) -> Value {
    json!({"say": {"type": "assistant", "message": {"model": "claude-haiku-5-5", "id": "msg_99", "type": "message",
        "role": "assistant", "content": [{"type": "text", "text": text}], "stop_reason": null,
        "usage": {"input_tokens": 4, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 12000,
            "output_tokens": 40, "service_tier": "standard"}},
        "parent_tool_use_id": null, "session_id": SESSION}})
}

/// A stream that is the turn, the init, `steps` and a result.
fn stream(root: &TempRoot, steps: &[Value]) -> PathBuf {
    stream_named(root, "hosts.jsonl", steps)
}

/// [`stream`] in the file `name`, for a test that plays more than one.
pub(super) fn stream_named(root: &TempRoot, name: &str, steps: &[Value]) -> PathBuf {
    let mut all = vec![
        json!({"expect": {"type": "user", "message": {"role": "user"}}}),
        said_line("permission-request", "system"),
    ];
    all.extend_from_slice(steps);
    all.push(assistant_text("Done."));
    all.push(said_line("permission-request", "result"));
    written(root, name, &all)
}

/// A step that holds fake Claude until the test makes `path`.
fn waits_for(path: &Path) -> Value {
    json!({"wait_file": path.display().to_string()})
}

// ---- reading the run ---------------------------------------------------------------------------------------------

fn events_of(fx: &Fixture) -> Vec<Event> {
    fx.daemon.as_ref().unwrap().events_since(0).unwrap()
}

#[derive(Debug, PartialEq)]
struct Decision {
    call: String,
    layer: GuardLayer,
    verdict: GuardVerdict,
    rule: Option<String>,
    scope: GuardScope,
    actor: ActorKind,
    host: Option<String>,
}

fn decisions(fx: &Fixture, run: &str) -> Vec<Decision> {
    events_of(fx)
        .into_iter()
        .filter_map(|event| match event.body {
            EventBody::GuardDecision {
                run: of,
                tool_call_id,
                layer,
                verdict,
                rule,
                scope,
                actor,
                host,
                ..
            } if of == run => Some(Decision {
                call: tool_call_id,
                layer,
                verdict,
                rule,
                scope,
                actor,
                host,
            }),
            _ => None,
        })
        .collect()
}

fn person(call: &str, verdict: GuardVerdict, scope: GuardScope, host: &str) -> Decision {
    Decision {
        call: call.into(),
        layer: GuardLayer::Person,
        verdict,
        rule: None,
        scope,
        actor: ActorKind::Person,
        host: Some(host.into()),
    }
}

fn held(fx: &Fixture, run: &str) -> Vec<HeldHost> {
    fx.phases.held_hosts(run)
}

fn builder_holds(host: &str) -> HeldHost {
    HeldHost {
        host: host.into(),
        role: BUILDER.into(),
    }
}

/// The host item of `run` that asks about `host`.
fn wait_host_item(fx: &mut Fixture, run: &str, host: &str) -> QueueItem {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let found = fx.queue(run).into_iter().find(|item| {
            item.kind == QueueKind::NetworkHost
                && item.host.as_ref().is_some_and(|ask| ask.host == host)
        });
        if let Some(item) = found {
            return item;
        }
        assert!(Instant::now() < until, "no host item for {host}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn reply(fx: &mut Fixture, item: &QueueItem, reply: HostReply) -> QueueAnswerResult {
    answer(fx, item, QueueAnswer::Host { reply })
}

fn no() -> HostReply {
    HostReply::Deny {
        message: Some("No.".into()),
    }
}

fn revoke(fx: &mut Fixture, run: &str, host: &str) -> RunRevokeHostResult {
    call(
        fx,
        "run.revoke_host",
        &RunRevokeHostParams {
            run: run.into(),
            host: host.into(),
        },
    )
}

fn refusal_of(result: RunRevokeHostResult) -> String {
    match result {
        RunRevokeHostResult::Refused { message } => message,
        other => panic!("the revoke should be refused, and gave {other:?}"),
    }
}

fn run_of(root: &TempRoot, steps: &[Value]) -> (Fixture, String) {
    let recording = stream(root, steps);
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, Setup::default()));
    let run = started(&mut fx, &board, &key);
    (fx, run)
}

// ---- the kind ----------------------------------------------------------------------------------------------------

#[test]
fn a_sandbox_network_request_is_a_host_item_with_the_host_the_phase_and_the_role() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", "Registry.Distinctive.Example"),
            denied("req-01", "No."),
        ],
    );
    let item = wait_item(&mut fx, &run, QueueKind::NetworkHost);
    assert_eq!(
        item.host,
        Some(HostAsk {
            host: HOST.into(),
            role: BUILDER.into(),
            git: false
        })
    );
    assert_eq!(item.phase.as_deref(), Some("build"));
    assert_eq!(item.answers, [AnswerKind::Host]);
    let asked = item.permission.as_ref().expect("the request as it came");
    assert_eq!(asked.tool.as_deref(), Some("SandboxNetworkAccess"));
    assert!(item.title.contains(HOST), "{}", item.title);
    assert_eq!(reply(&mut fx, &item, no()), QueueAnswerResult::Done {});
    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn a_bash_request_is_still_a_permission_item() {
    let root = TempRoot::new();
    let recording = super::fake::recording("permission-request");
    let _ = &root;
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, Setup::default()));
    let run = started(&mut fx, &board, &key);
    let item = wait_item(&mut fx, &run, QueueKind::Permission);
    assert_eq!(item.host, None);
    assert_eq!(item.answers, [AnswerKind::Permission]);
}

#[test]
fn a_network_request_whose_host_is_not_a_name_is_an_ordinary_permission_item() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", "example.com:443"),
            denied("req-01", "No."),
        ],
    );
    let item = wait_item(&mut fx, &run, QueueKind::Permission);
    assert_eq!(item.host, None);
}

#[test]
fn a_host_item_is_refused_a_permission_answer_and_stays() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[asks("req-01", "toolu_01", HOST), denied("req-01", "No.")],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    let params = QueueAnswerParams {
        item: item.id.clone(),
        answer: QueueAnswer::Permission {
            reply: PermissionReply::Allow {},
        },
    };
    let (_, message) = rpc_error(&mut fx, "queue.answer", &params);
    assert!(
        message.contains("takes [Host], not Permission"),
        "{message}"
    );
    assert!(fx.queue(&run).iter().any(|held| held.id == item.id));
    assert_eq!(decisions(&fx, &run), []);
    reply(&mut fx, &item, no());
    wait_item(&mut fx, &run, QueueKind::Review);
}

// ---- allow for this run ------------------------------------------------------------------------------------------

#[test]
fn allow_for_this_run_tells_claude_allow_writes_a_run_decision_and_holds_the_host_for_the_role() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[asks("req-01", "toolu_01", HOST), allowed("req-01", HOST)],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    assert_eq!(
        reply(&mut fx, &item, HostReply::AllowRun {}),
        QueueAnswerResult::Done {}
    );
    wait_item(&mut fx, &run, QueueKind::Review);

    assert_eq!(
        decisions(&fx, &run),
        [person(
            "toolu_01",
            GuardVerdict::Allow,
            GuardScope::Run,
            HOST
        )]
    );
    assert!(
        fx.queue(&run)
            .iter()
            .all(|item| item.kind != QueueKind::NetworkHost)
    );
}

#[test]
fn deny_tells_claude_deny_and_holds_nothing() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[asks("req-01", "toolu_01", HOST), denied("req-01", "No.")],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    assert_eq!(reply(&mut fx, &item, no()), QueueAnswerResult::Done {});
    wait_item(&mut fx, &run, QueueKind::Review);

    assert_eq!(
        decisions(&fx, &run),
        [person(
            "toolu_01",
            GuardVerdict::Deny,
            GuardScope::Once,
            HOST
        )]
    );
    assert_eq!(held(&fx, &run), []);
}

#[test]
fn a_later_request_for_the_held_host_is_answered_with_no_item_and_another_host_asks() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", HOST),
            allowed("req-01", HOST),
            asks("req-02", "toolu_02", HOST),
            allowed("req-02", HOST),
            asks("req-03", "toolu_03", OTHER),
            denied("req-03", "No."),
        ],
    );
    let first = wait_host_item(&mut fx, &run, HOST);
    reply(&mut fx, &first, HostReply::AllowRun {});
    // The second request for the host is answered by the daemon, so the next item is the other host's.
    let other = wait_host_item(&mut fx, &run, OTHER);
    assert!(
        fx.queue(&run)
            .iter()
            .all(|item| item.id == other.id || item.kind != QueueKind::NetworkHost),
        "the held host got no card"
    );
    reply(&mut fx, &other, no());
    wait_item(&mut fx, &run, QueueKind::Review);

    // The daemon's allow for the second request can be written before the person's decision on the first: Claude asks
    // again as soon as it has the allow, on the watcher that also reads the shim's reply to the answer. So the two
    // are compared by the call they name.
    let mut written = decisions(&fx, &run);
    written.sort_by(|a, b| a.call.cmp(&b.call));
    assert_eq!(
        written,
        [
            person("toolu_01", GuardVerdict::Allow, GuardScope::Run, HOST),
            Decision {
                call: "toolu_02".into(),
                layer: GuardLayer::Harness,
                verdict: GuardVerdict::Allow,
                rule: None,
                scope: GuardScope::Run,
                actor: ActorKind::Workflow,
                host: Some(HOST.into()),
            },
            person("toolu_03", GuardVerdict::Deny, GuardScope::Once, OTHER),
        ]
    );
    // The request and the daemon's answer are on the run, as the daemon's own and not a person's.
    let by_daemon = events_of(&fx).into_iter().any(|event| {
        let allowed_req_02 = matches!(
            event.body,
            EventBody::PermissionAnswered { ref request, answer: PermissionAnswer::Allow, .. } if request == "req-02"
        );
        allowed_req_02 && event.actor.kind == ActorKind::Workflow
    });
    assert!(by_daemon);
}

/// The item of `run` that holds the request `request`.
fn item_of_request(fx: &mut Fixture, run: &str, request: &str) -> QueueItem {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let found = fx
            .queue(run)
            .into_iter()
            .find(|item| item.id.ends_with(&format!("-perm-{request}")));
        if let Some(item) = found {
            return item;
        }
        assert!(Instant::now() < until, "no item for {request}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn allow_for_this_run_also_answers_the_other_open_card_for_the_same_host_and_role() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", HOST),
            asks("req-02", "toolu_02", HOST),
            asks("req-03", "toolu_03", OTHER),
            allowed("req-01", HOST),
            allowed("req-02", HOST),
            denied("req-03", "No."),
        ],
    );
    // The last request is queued after the others, so all three cards are open when it shows.
    let other = wait_host_item(&mut fx, &run, OTHER);
    let first = item_of_request(&mut fx, &run, "req-01");
    reply(&mut fx, &first, HostReply::AllowRun {});

    // The card of req-02 is answered by the daemon; only the other host's card stays.
    let cards: Vec<String> = fx
        .queue(&run)
        .into_iter()
        .filter(|item| item.kind == QueueKind::NetworkHost)
        .map(|item| item.id)
        .collect();
    assert_eq!(cards, std::slice::from_ref(&other.id));
    reply(&mut fx, &other, no());
    wait_item(&mut fx, &run, QueueKind::Review);

    let mut written = decisions(&fx, &run);
    written.sort_by(|a, b| a.call.cmp(&b.call));
    assert_eq!(
        written,
        [
            person("toolu_01", GuardVerdict::Allow, GuardScope::Run, HOST),
            Decision {
                call: "toolu_02".into(),
                layer: GuardLayer::Harness,
                verdict: GuardVerdict::Allow,
                rule: None,
                scope: GuardScope::Run,
                actor: ActorKind::Workflow,
                host: Some(HOST.into()),
            },
            person("toolu_03", GuardVerdict::Deny, GuardScope::Once, OTHER),
        ]
    );
    // The card was asked once: the daemon's answer adds no second request event.
    let asked = events_of(&fx)
        .into_iter()
        .filter(|event| {
            matches!(&event.body, EventBody::PermissionRequested { request, .. } if request == "req-02")
        })
        .count();
    assert_eq!(asked, 1);
}

#[test]
fn allow_for_the_phase_leaves_the_other_open_card_for_the_same_host_asking() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", "github.com"),
            asks("req-02", "toolu_02", "github.com"),
            allowed("req-01", "github.com"),
            denied("req-02", "No."),
        ],
    );
    let second = item_of_request(&mut fx, &run, "req-02");
    let first = item_of_request(&mut fx, &run, "req-01");
    reply(&mut fx, &first, HostReply::AllowPhase {});
    assert!(fx.queue(&run).iter().any(|item| item.id == second.id));
    reply(&mut fx, &second, no());
    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn run_record_carries_the_held_hosts_with_role_and_time_until_revoked_or_the_run_ends() {
    let root = TempRoot::new();
    let go = root.join("go");
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", HOST),
            allowed("req-01", HOST),
            waits_for(&go),
        ],
    );
    assert_eq!(record_of(&mut fx, &run).held_hosts, []);
    let item = wait_host_item(&mut fx, &run, HOST);
    reply(&mut fx, &item, HostReply::AllowRun {});

    let given_at = events_of(&fx)
        .into_iter()
        .find_map(|event| match event.body {
            EventBody::GuardDecision {
                layer: GuardLayer::Person,
                host: Some(_),
                ..
            } => Some(event.wall_ms),
            _ => None,
        })
        .expect("the person's decision");
    assert_eq!(
        record_of(&mut fx, &run).held_hosts,
        [HeldHostRecord {
            host: HOST.into(),
            role: BUILDER.into(),
            since_ms: given_at
        }]
    );

    revoke(&mut fx, &run, HOST);
    assert_eq!(record_of(&mut fx, &run).held_hosts, []);

    // The run goes on to its end, and the record has none.
    fs::write(&go, "").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);
    assert_eq!(record_of(&mut fx, &run).held_hosts, []);
}

#[test]
fn run_record_has_no_held_hosts_after_the_run_ended() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[asks("req-01", "toolu_01", HOST), allowed("req-01", HOST)],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    reply(&mut fx, &item, HostReply::AllowRun {});
    wait_ended(&mut fx, &run);
    assert_eq!(record_of(&mut fx, &run).held_hosts, []);
}

// ---- a git host --------------------------------------------------------------------------------------------------

#[test]
fn a_git_host_takes_allow_for_this_phase_and_holds_nothing_so_the_next_request_asks_again() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", "github.com"),
            allowed("req-01", "github.com"),
            asks("req-02", "toolu_02", "github.com"),
            denied("req-02", "No."),
        ],
    );
    let first = wait_host_item(&mut fx, &run, "github.com");
    assert!(first.host.as_ref().unwrap().git);
    assert_eq!(
        reply(&mut fx, &first, HostReply::AllowPhase {}),
        QueueAnswerResult::Done {}
    );
    // Nothing is held, so the second request asks, with a card of its own.
    let again = wait_host_item(&mut fx, &run, "github.com");
    assert_ne!(again.id, first.id);
    assert_eq!(held(&fx, &run), []);
    reply(&mut fx, &again, no());
    wait_item(&mut fx, &run, QueueKind::Review);

    assert_eq!(
        decisions(&fx, &run),
        [
            person(
                "toolu_01",
                GuardVerdict::Allow,
                GuardScope::Phase,
                "github.com"
            ),
            person(
                "toolu_02",
                GuardVerdict::Deny,
                GuardScope::Once,
                "github.com"
            ),
        ]
    );
}

#[test]
fn allow_for_this_run_is_refused_for_a_git_host_and_a_name_under_one_and_the_item_stays() {
    for host in ["github.com", "gist.github.com", "gitlab.com"] {
        let root = TempRoot::new();
        let (mut fx, run) = run_of(
            &root,
            &[asks("req-01", "toolu_01", host), allowed("req-01", host)],
        );
        let item = wait_host_item(&mut fx, &run, host);
        assert!(item.host.as_ref().unwrap().git, "{host}");
        match reply(&mut fx, &item, HostReply::AllowRun {}) {
            QueueAnswerResult::Refused { message } => {
                assert!(message.contains(host), "{message}");
                assert!(message.contains("this phase only"), "{message}");
            }
            other => panic!("{host}: allow for the run should be refused, and gave {other:?}"),
        }
        assert_eq!(held(&fx, &run), [], "{host}");
        assert_eq!(decisions(&fx, &run), [], "{host}");
        assert!(
            fx.queue(&run).iter().any(|held| held.id == item.id),
            "{host}: the item stays"
        );
        // Allow for this phase works on the same item.
        assert_eq!(
            reply(&mut fx, &item, HostReply::AllowPhase {}),
            QueueAnswerResult::Done {}
        );
        wait_item(&mut fx, &run, QueueKind::Review);
    }
}

// ---- Revoke ------------------------------------------------------------------------------------------------------

#[test]
fn revoke_ends_the_held_allow_writes_a_deny_decision_with_scope_run_and_a_second_revoke_is_refused()
{
    let root = TempRoot::new();
    let go = root.join("go");
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", HOST),
            allowed("req-01", HOST),
            waits_for(&go),
        ],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    reply(&mut fx, &item, HostReply::AllowRun {});
    assert_eq!(held(&fx, &run), [builder_holds(HOST)]);

    assert_eq!(revoke(&mut fx, &run, HOST), RunRevokeHostResult::Revoked {});
    assert_eq!(held(&fx, &run), []);
    let written = decisions(&fx, &run);
    assert_eq!(written.len(), 2);
    assert_eq!(
        (
            written[1].layer,
            written[1].verdict,
            written[1].scope,
            written[1].actor
        ),
        (
            GuardLayer::Person,
            GuardVerdict::Deny,
            GuardScope::Run,
            ActorKind::Person
        )
    );
    assert_eq!(written[1].host.as_deref(), Some(HOST));

    assert!(refusal_of(revoke(&mut fx, &run, HOST)).contains("holds no allow"));
    fs::write(&go, "").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn a_revoke_for_a_host_that_was_never_allowed_is_refused_with_a_message_and_writes_nothing() {
    let root = TempRoot::new();
    let go = root.join("go");
    let (mut fx, run) = run_of(&root, &[waits_for(&go)]);
    let message = refusal_of(revoke(&mut fx, &run, HOST));
    assert!(
        message.contains(HOST) && message.contains("holds no allow"),
        "{message}"
    );
    assert_eq!(decisions(&fx, &run), []);
    fs::write(&go, "").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);
}

#[test]
fn a_run_that_ended_holds_nothing_and_a_revoke_after_the_end_is_refused_with_a_message() {
    let root = TempRoot::new();
    let (mut fx, run) = run_of(
        &root,
        &[asks("req-01", "toolu_01", HOST), allowed("req-01", HOST)],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    reply(&mut fx, &item, HostReply::AllowRun {});
    wait_ended(&mut fx, &run);

    assert_eq!(held(&fx, &run), []);
    assert!(refusal_of(revoke(&mut fx, &run, HOST)).contains("has ended"));
    // The daemon does not bring the allow back when it starts again.
    fx.stop_daemon();
    fx.start_daemon();
    assert_eq!(held(&fx, &run), []);
}

// ---- a restart ---------------------------------------------------------------------------------------------------

#[test]
fn a_held_allow_survives_a_daemon_restart_and_the_next_request_is_answered_with_no_item() {
    let root = TempRoot::new();
    let go = root.join("go");
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", HOST),
            allowed("req-01", HOST),
            waits_for(&go),
            asks("req-02", "toolu_02", HOST),
            allowed("req-02", HOST),
        ],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    reply(&mut fx, &item, HostReply::AllowRun {});
    fx.stop_daemon();
    fx.start_daemon();
    assert_eq!(held(&fx, &run), [builder_holds(HOST)]);

    fs::write(&go, "").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);
    assert!(
        fx.queue(&run)
            .iter()
            .all(|item| item.kind != QueueKind::NetworkHost)
    );
    let written = decisions(&fx, &run);
    assert_eq!(written.len(), 2);
    assert_eq!(
        (
            written[1].layer,
            written[1].verdict,
            written[1].scope,
            written[1].call.as_str()
        ),
        (
            GuardLayer::Harness,
            GuardVerdict::Allow,
            GuardScope::Run,
            "toolu_02"
        )
    );
}

#[test]
fn a_revoke_is_kept_across_a_restart_too() {
    let root = TempRoot::new();
    let go = root.join("go");
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", HOST),
            allowed("req-01", HOST),
            waits_for(&go),
        ],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    reply(&mut fx, &item, HostReply::AllowRun {});
    revoke(&mut fx, &run, HOST);
    fx.stop_daemon();
    fx.start_daemon();
    assert_eq!(held(&fx, &run), []);
    fs::write(&go, "").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);
}

// ---- no person present -------------------------------------------------------------------------------------------

#[test]
fn with_no_person_present_a_host_request_is_refused_with_the_message_recorded_and_the_run_goes_on()
{
    let root = TempRoot::new();
    let message = format!(
        "Reaching {HOST} was refused. Rule: no person is present for this run, so a request that would ask is refused. \
         Instead: ask the person to run this, or take another way."
    );
    let recording = stream(
        &root,
        &[asks("req-01", "toolu_01", HOST), denied("req-01", &message)],
    );
    let (mut fx, board, key) = quick_in(Fixture::new(&recording, Setup::default()));
    let mut params = start_params(&board, &[key.as_str()], None);
    params.presence = Presence::Absent;
    let run = match start(&mut fx, &params) {
        RunStartResult::Started { run } => run,
        RunStartResult::Refused { problems } => panic!("refused: {problems:?}"),
    };
    wait_ended(&mut fx, &run);

    assert_eq!(
        decisions(&fx, &run),
        [Decision {
            call: "toolu_01".into(),
            layer: GuardLayer::Harness,
            verdict: GuardVerdict::Deny,
            rule: Some("no-person-present".into()),
            scope: GuardScope::Once,
            actor: ActorKind::Workflow,
            host: Some(HOST.into()),
        }]
    );
    assert!(
        fx.queue(&run)
            .iter()
            .all(|item| item.kind != QueueKind::NetworkHost)
    );
    assert_eq!(held(&fx, &run), []);
}

// ---- nothing for Claude to read ----------------------------------------------------------------------------------

/// Every file below `dir`, by path, with its text.
fn files_below(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                found.push((path.clone(), fs::read_to_string(&path).unwrap_or_default()));
            }
        }
    }
    found.sort();
    found
}

#[test]
fn a_host_allow_is_written_to_no_file_in_the_snapshot_nor_in_the_homes_claude_folder() {
    let root = TempRoot::new();
    let go = root.join("go");
    let (mut fx, run) = run_of(
        &root,
        &[
            asks("req-01", "toolu_01", HOST),
            allowed("req-01", HOST),
            waits_for(&go),
        ],
    );
    let item = wait_host_item(&mut fx, &run, HOST);
    let snapshot = fx.paths().runs_dir.join(&run).join("snapshot");
    let before = files_below(&snapshot);
    assert!(!before.is_empty(), "the snapshot has files");
    reply(&mut fx, &item, HostReply::AllowRun {});
    assert_eq!(held(&fx, &run), [builder_holds(HOST)]);

    assert_eq!(files_below(&snapshot), before, "the snapshot is as it was");
    for (path, text) in files_below(&snapshot)
        .into_iter()
        .chain(files_below(&fx.root.join("home/.claude")))
    {
        assert!(!text.contains(HOST), "{} names the host", path.display());
    }
    fs::write(&go, "").unwrap();
    wait_item(&mut fx, &run, QueueKind::Review);
}
