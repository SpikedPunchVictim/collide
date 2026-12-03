---
id: ts-0253-et
kind: task
status: ready
title: "A host the run wants: held allows and Revoke"
owners: []
links:
  - { type: blocked-by, to: ts-0252-zh }
---

## Goal

The daemon's side of "a host the run wants" (Stage 3e; 0.3, "Allow for this run is per host"). Claude's sandbox sends a
`SandboxNetworkAccess` request with the host (S15 P4, measured: `input: {host}`). Today it reaches the daemon as an
ordinary `can_use_tool` permission request (`read_control_request` and `permission_request` in
`host/src/adapters/claude/session.rs`, then `ask_permission` in `host/src/phases.rs`), shown as "The agent asks to use
SandboxNetworkAccess". This item makes it a request of its own kind, with two answers, a held allow, and a Revoke.
The card is `ts-0254-dc`'s.

## Success criteria

- **A kind of its own.** A request whose tool is `SandboxNetworkAccess` becomes a Queue item of a new kind (the
  name is an item decision; 0.11's table calls it "network host"), carrying the host, the phase and the role that
  asked. `QueueKind` and `AnswerKind` (`core/src/owner/queue.rs`) and the owner's answer type (`QueueAnswer`,
  `QueueAnswerParams`) take the new variants. Generated schemas and types are regenerated (`pnpm gen`).
- **Two answers.** Allow for this run (that host) and Deny. Both answer Claude with `behavior` `allow` or `deny` as
  a permission answer does; Collide never sends `updatedPermissions` or `addRules` (0.3, S14 Q1). There is no Allow
  once: Claude keeps an allow for a host until its session ends and asks again after a deny (`ts-0243-zv`, measured),
  so a once cannot be kept (owner, 2026-12-02).
- **A git host** (`GIT_HOSTS` in `core/src/run_hosts.rs`, `github.com` and `gitlab.com`, plus the hosts of the run
  repository's remotes from `remote_hosts` in `host/src/run_hosts.rs`, and any name under one of them, as
  `resolve_run_hosts` decides it; `ts-0248-nz`) takes Allow for this phase and Deny (owner, 2026-12-02). Allow for
  this phase answers Claude `allow`, writes a decision with scope `phase`, and holds nothing, so the next phase asks
  again. An Allow for this run for such a host is refused by the daemon with a message, whatever the client sends.
- **The held allow.** Allow for this run writes a `GuardDecision` (`ts-0252-zh`) with the host, scope `run`, verdict
  allow, actor person, and the role of the phase. The daemon rebuilds its table of held allows from those events
  at start, so a restart keeps them (replay, as the Queue and the run state are rebuilt). A later request for the
  same host from a phase of the same role in the same run is answered Allow without a card, and writes a decision
  (layer harness, scope `run`). A request for another host asks. A phase of another role asks again (open question
  22). The next run starts with none: the table is keyed by run.
- **Revoke.** A new owner method (the name is an item decision) ends a held allow for one host in a run. It writes a
  decision with verdict deny and scope `run`, which replay reads as ending the earlier allow. After Revoke the next
  request for that host, from the next phase on, asks again. Claude keeps the allow until its session ends
  (`ts-0243-zv`, measured), so inside the current phase the host stays reachable; the page says so in words. Undo of
  the allow, where the Loop page has one, calls the same method.
- **A run's end.** Held allows end with the run: a finished, stopped or failed run's table entries are dropped, and a
  Revoke after the end is refused with a message.
- **Presence absent** (`ts-0251-fc`): the request is refused with the rule's message (what was refused: the host; the
  rule: "no person is present"; what to do instead), recorded as a `harness` decision, and the run goes on.
- **`collide run`** (`handle_item` in `host/src/run_cli.rs`) handles the new kind: it prints the host and takes
  allow or deny. An allow there is for this phase, as a git host's is: the daemon holds nothing (the terminal has no
  Revoke).
- A host allow is written to no file Claude reads, and not to the snapshot's settings (0.3: Collide holds the allow,
  not the agent).

## Tests

Write these first, over fake Claude (`host/tests/adapters/claude/fixtures/fake_claude.py`) and the daemon's phase
tests:

- A `SandboxNetworkAccess` request becomes a host item with the host, phase and role; a `Bash` request is still a
  permission item.
- Allow for this phase (a git host): Claude gets `allow`, a decision with scope `phase` is written, no allow is
  held, and a request for the host from the next phase asks again.
- Allow for this run: the next request for the host, same role, is answered with no item; another host asks.
- A phase of another role asks again for the same host.
- A git host (`github.com`): Allow for this run is refused with a message; Allow for this phase works.
- Revoke: after it, the next phase's request asks; a Revoke for a host never allowed is refused.
- Replay: stop the daemon after an Allow for this run and start it again; the next request is answered with no
  item. The daemon-restart helper of the existing phase tests is used.
- A second run starts with no held allows.
- Presence absent: the request is refused with the message, a `harness` decision is written, the run reaches its end.
- `run_cli`: the new kind prints the host and takes allow (for this phase) and deny.
- Core: the new variants round-trip; the schema test is current.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "A host the run wants" and the host-card criterion; 0.3 ("Allow for this run is
  per host"); 0.11 (the keyboard table: `r` on a host, the git-host warning); open questions 22 and 33.
- The decision is the event (`ts-0252-zh`), so the table is a view over the log. The builder does not add a second
  store.
- The sandbox's network list (`ts-0249-zx`) holds the pack's and the board's hosts. A host that Claude asks about and
  the person allows is not added to the snapshot's settings: the settings are written once at the phase start.
- Stage 3f's proxy asks through the same card for the whole process (a different request, `EgressDecision`); this
  item's kind and held table are built so that 3f adds a source, not a second table.
- Area: `core` (`owner/queue.rs`, `owner.rs`), `host` (`phases.rs`, `adapters/claude/session.rs`, the owner methods,
  `run_cli.rs`), the generated files.

### Built

- `core/src/agent.rs`: `HOST_REQUEST_TOOL` (`SandboxNetworkAccess`, the one const; `adapters/claude/session.rs` now uses
  it) and `PermissionRequest::network_host()`: the lowercase host when the tool is the host tool and `input.host` is a
  name (`run_hosts::check_host`); anything else (an `example.com:443`, a missing input) is an ordinary permission
  request.
- `core/src/owner/queue.rs`: `QueueKind::NetworkHost` (`network_host`), `AnswerKind::Host` (`host`), `HostAsk { host,
  role, git }`, `QueueItem.host: Option<HostAsk>` (left out when none), `HostReply` (`allow_run`, `allow_phase`,
  `deny { message }`, tagged `type`) and `QueueAnswer::Host { reply }`. There is no allow once, no always, and no field
  that could carry `updatedPermissions` or `addRules`.
- `core/src/owner/run.rs`, `core/src/owner.rs`, `core/src/schema.rs`: `run.revoke_host` (`RunRevokeHostParams { run,
  host }`; `RunRevokeHostResult` is `revoked` or `refused { message }`), in the `run` family, registered.
- `core/src/run_hosts.rs`: `RunHosts.git_hosts` (the full set: `GIT_HOSTS` and the caller's, sorted), `serves_git`
  (equal, or a name under one; `notgithub.com` does not match) and `is_git_host`. `resolve_run_hosts` uses them.
- `core/src/presence.rs`: `refusal_message` names a host request as "Reaching <host>" in place of the tool, and its
  reason (which is the host) is left out as it repeats the input.
- `host/src/held_hosts.rs` (new): the held table as a view over the log. `HeldHosts::apply` reads one event: a
  `guard.decision` with a host and scope `run` holds (allow) or ends (deny) the host for the role of the phase, and a
  `run.transition` to ended, failed or stopped drops the run's entries. Keyed by run, so the next run has none.
- `host/src/phases.rs`: `HostFacts`/`HostFactsOf`/`PhasesConfig.host_facts` (role of a phase and the run's git hosts);
  `host_item` and `request_item` (a host request is a `network_host` item with `HostAsk`, others stay permission items;
  `ask_permission`, `keep_permission_items` after a restart and `drop_stale_permission_items` use them); in `pump_feed`
  the order is presence first (a refusal), then the held table (`allow_held`: the daemon answers `allow`, no card, a
  `harness` decision with scope `run`), then the card. `Decision` gained `scope` and `host`. `answer_host` (AllowRun
  refused for a git host with a message; AllowRun holds the host before the answer is sent; AllowPhase and Deny hold
  nothing), `revoke_host`, `held_hosts`; `answer_permission` and `answer_host` share `pending_request` and `deliver`;
  `append_event` applies each stored event to the table and `Phases::new` rebuilds it from the log (replay).
- `host/src/file_run.rs` (`FileRuns::host_facts`, a git-hosts map apart from `live`, as `presences` is; the `Host`
  answer arm), `host/src/daemon.rs` (`run.revoke_host` handler, run agents refused; `DaemonOptions.host_facts` for a
  test of two roles), `host/src/run_cli.rs` (`collide run` prints "The run wants to reach <host>.", asks "Allow this
  phase to reach it? [y/N]", sends `allow_phase` or `deny`; no answer leaves it pending), `host: None` in the other
  `QueueItem` builders.
- App, forced by the types only: `QUEUE_KIND_WORDS.network_host` ("Wants to reach a host"), `ANSWER_WORDS.host`
  ("Allow") in `app/src/components/words.ts`, and `'run.revoke_host'` in `app/src/owner/methods.ts`. `pnpm gen` was
  run; `schemas/` and `packages/pack-sdk/src/generated/` are in step.
- Tests: `core/tests/network_host.rs` (13), `host/tests/held_hosts.rs` (11), `host/tests/adapters/claude/host_allows.rs`
  (16: the item, Bash still a permission item, a non-name host, a wrong answer kind, allow for the run, deny, repeat
  and another host, git host allow for the phase, AllowRun refused for `github.com`, `gist.github.com` and
  `gitlab.com`, Revoke, Revoke of a never-allowed host, Revoke after the end, replay after a restart, a Revoke kept
  across a restart, presence absent, no file of the snapshot or `~/.claude` naming the host), `phase_hosts.rs` (6: two
  phases of one run with a role each: same role gets no card, another host asks, another role asks, next phase asks
  after Revoke, an allow for the phase holds nothing, the next run has none), `run_command.rs` (3, the `collide run`
  kind) and the Revoke sample in `core/tests/owner_protocol.rs`. `decisions.rs`
  `a_host_request_has_the_host_as_its_reason` now waits for a `NetworkHost` item (same assertions on the request).
- Seen red at runtime (with the new code stubbed to the old behavior: `request_item` never making a host item, and the
  `NetworkHost` arm of `run_cli` off; both restored): 21 of 27 failed, namely 12 of `host_allows` (item, deny, allow
  for the run, git host x2, Revoke, repeat, restart x2, Revoke after end, snapshot, wrong answer kind), the 6
  `phase_hosts` tests (20 s time-out on the missing host item), `run_command` allow-phase and deny, and `decisions`
  `a_host_request_has_the_host_as_its_reason`. Green with the stub, as they should be: Bash as a permission item, a
  non-name host, Revoke of a never-allowed host, presence absent, and the no-answer `collide run` test. The first run
  of `host_allows` before any host code (stubs only) also failed 14 of 17 and the presence test on `host: None`. Not
  seen red: the core tests and `held_hosts` (written with the types and the table).
- Final runs after the last edit are in the report: `cargo nextest run --workspace`, clippy, fmt, `pnpm test`,
  `pnpm typecheck`, app build, `build:packs`, `pnpm check`.
- Review fix: `HeldHosts::apply` holds a host only on a person's allow. The daemon's own allow (layer `harness`) of
  a host it holds can be written after a Revoke that raced it; read as a hold, it brought the host back at the next
  start. Tests: `the_daemon_s_own_allow_written_after_a_revoke_does_not_hold_the_host_again` and
  `the_daemon_s_own_allow_alone_holds_nothing` in `host/tests/held_hosts.rs`, both seen red first.

### Decisions for the owner

- Names: kind `network_host`, answer kind `host`, reply `allow_run` | `allow_phase` | `deny`, `QueueItem.host`
  (`host`, `role`, `git`), method `run.revoke_host`. Alternative: reuse `permission` with a flag; recommendation: keep
  the kind of its own, as the item says.
- Allow for the phase is accepted for any host, not only a git host: it writes a `phase` decision and holds nothing.
  Alternative: refuse it for a non-git host. Recommendation: accept; `collide run` has only this answer.
- A Revoke decision has an empty `tool_call_id` and the phase of the allow it ends. The decision names no call because
  none is being answered. Alternative: an optional `tool_call_id`; recommendation: keep.
- Role: the plan text says the role comes from "the phase's own record", which the code does not store. The daemon takes
  it from `HostFacts` (the built-in builder for file runs, a test hook for others). Recommendation: when a second role
  is real, store it with the phase record and read it there; the table already keys by role.
- Order in the log: the daemon's allow for a repeat request can be written before the person's decision on the first,
  because Claude asks again as soon as it has the allow and the watcher that reads it is the one that reads the shim's
  reply. The hold is made before the answer is sent so the repeat never asks. Alternative: write the person's events
  before sending (a failed send would then leave a false record). Recommendation: keep.
- A request already pending for the same host when an allow for the run is given still gets its own card. Alternative:
  answer those too. Recommendation: do it with the card in `ts-0254-dc` if wanted.
- Refusal wording for hosts: "Reaching <host> was refused. Rule: no person is present for this run, so a request that
  would ask is refused. Instead: ask the person to run this, or take another way." Alternative: name `run.hosts` as the
  way to list it. Recommendation: add that line when the settings page exists.
- `RunHosts.git_hosts` is new on the resolve result, so the card (`ts-0254-dc`) and the daemon read one list.
  `run.record` does not yet carry the held hosts; recommend `ts-0254-dc` adds `held_hosts` to it for the Undo.

### Not done, by design

- The host card, its buttons, the git-host warning, Revoke and Undo controls: `ts-0254-dc` (the app only got the words
  its types force).
- The proxy's `EgressDecision` source: Stage 3f adds a source for the same table and kind.
- Settings are not touched: an allow is held by the daemon and written to no file Claude reads, nor to the snapshot.
