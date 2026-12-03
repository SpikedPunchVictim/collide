---
id: ts-0252-zh
kind: task
status: ready
title: "The decision record and the tool-call count"
owners: []
links:
  - { type: blocked-by, to: ts-0251-fc }
---

## Goal

The decision record (0.3, "The decision record"; 0.13): a `GuardDecision` event for each answer Collide gives, the
hook's denials and the person's answers included, with no command text; the reason a call asked, carried from Claude
to the card; and a count of the run's tool calls from the stream, beside the decisions. A call Claude allows itself
never reaches Collide and has no decision, so the count is the only trace of it.

This item is the event contract. `ts-0251-fc`'s refusals, `ts-0253-et`'s host allows and `ts-0254-dc`'s card use it.

## Success criteria

- **The event.** `EventBody::GuardDecision` (`core/src/events.rs`) with `run`, `phase`, `tool_call_id`, `layer`,
  `verdict`, `rule`, `scope`, `actor` and `program`, the fields of 0.3 (`program` is the listed program of a hook
  denial, else absent). `layer` is `hook`, `person`, `harness` or `sandbox`, and `proxy` is named now and documented
  as unused until Stage 3f (so 3f changes no schema). `verdict` is allow or deny. `scope` is `once`, `phase` or
  `run` (`phase`: a git host's allow, `ts-0253-et`). No field holds command text: the shim journal holds that
  (0.2). The event has an `EventKind` with its dotted name, is in the
  kind list, and has a stage: the `Stage` enum (`core/src/stage.rs`) has no 3e yet, so this item adds it.
- **Host and role.** 0.3's field list has no host and no role, and `ts-0253-et` must rebuild a host allow by replay
  with both. This item adds an optional `host` to the event; the role is found from the phase's own record. The
  builder does not leave replay to parse `rule` text.
- **Who writes it.** The person's answer (`answer_permission` in `host/src/phases.rs`) writes layer `person`, with
  verdict and scope. A hook denial (a `ToolRefused` with cause hook, `refusal_cause` in
  `host/src/adapters/claude/session.rs`) writes layer `hook`, verdict deny, the `rule` and the `program`. How the rule
  reaches the record: the refusal message of `ts-0245-bz` carries a fixed machine-readable token for the entry, read
  back from the stream's `tool_result_meta`, never parsed from prose. `ts-0251-fc`'s and `ts-0253-et`'s refusals write
  layer `harness`. What writes layer `sandbox` in this stage is not defined in the plan (a gap in the stage's text):
  the builder writes none unless the stream gives a sandbox denial that names its rule, and says so.
- **The reason on the card.** `PermissionRequest` (`core/src/agent.rs`) carries Claude's `decision_reason` today
  and drops `decision_reason_type` (`permission_request` in `session.rs`). This item carries both (S15 R2: the
  remaining Bash asks are Claude's own text checks; `decision_reason_type` is `hook` in the existing test). For a host
  request the reason is the host. The Loop page shows it (`ts-0254-dc`).
- **The count.** The run's record (`RunRecordResult`, `core/src/owner/run.rs`) has a count of tool calls, taken from
  the stream (0.13): each tool call event counts once, including calls Claude allowed itself. A run with no calls
  shows 0, never absent. The record keeps it across a daemon restart and a `--resume`.
- The count is not the number of decisions and the record does not say so: a run with 12 calls and 2 decisions has
  both numbers.
- The generated schemas and `packages/pack-sdk/src/generated/` are regenerated (`pnpm gen`); a change to an event is
  a schema change, and the schema test is current.
- Events are written to the run's log as other events are, and `run.record` returns them in order.

## Tests

Write these first:

- Core: `GuardDecision` serialises with each layer, verdict and scope; a payload with unknown fields is refused (the
  catalogue's `deny_unknown_fields`); `EventKind::stage()` answers 3e; the kind list and dotted name are consistent;
  the generated schemas are current. No field can hold a command string (a type-level check: no free-text field other
  than `rule`, and `rule` is a name).
- Host, over fake Claude: a permission request answered Allow writes a `person` decision with scope `once`; a
  `Deny` writes one with verdict deny; a recorded `ToolRefused` from a hook writes a `hook` decision with the rule and
  program; none contains the command text of its input (a distinctive string in the input).
- A stream with 5 tool calls, 2 asked and 3 allowed by Claude, gives `tool_calls: 5` and 2 decisions.
- The count survives a daemon restart (the rebuilt run record has the same count).
- The permission request carries `decision_reason_type` and `decision_reason` to the Queue item.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The decision record"; 0.3, "The decision record"; 0.13 (the run record and its
  counts); 0.4 and 0.8 for the event catalogue's rules (a change to an event is a schema change).
- Claude's `permission_decision.source` is `hook`, `user_reject` (Collide's own deny) or `config` (a rule or an
  auto-deny); `refusal_cause` already reads it from the stream's metadata, never from the result's text (S9).
- The shim journal holds the commands (0.2), so the event log stays free of them.
- Area: `core` (`events.rs`, `stage.rs`, `agent.rs`, `owner/run.rs`), `host` (`phases.rs`,
  `adapters/claude/session.rs`), the generated files.
- Carried from `ts-0251-fc` (review): a request still pending when the daemon restarts, on a run that is `absent`, is
  queued again when the session is rebuilt (`keep_permission_items` in `Phases::new` has no link to answer through).
  Refuse it once the rebuilt phase has its link, through the same place the refusal is recorded, and test the restart.
