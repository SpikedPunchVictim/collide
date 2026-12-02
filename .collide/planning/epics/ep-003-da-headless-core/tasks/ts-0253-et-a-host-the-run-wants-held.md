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
