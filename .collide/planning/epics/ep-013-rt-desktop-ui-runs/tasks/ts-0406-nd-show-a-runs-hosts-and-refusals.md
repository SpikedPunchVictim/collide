---
id: ts-0406-nd
kind: task
status: active
title: "Show a run's allowed hosts and its refusals on the Overview"
owners: []
links:
  - { type: blocked-by, to: ts-0346-bt }
---

## Goal

Finish the allows panel (revision 36). Allowed hosts with Revoke are shown today.

## Success criteria

- Hosts of Claude's sandbox and of a run's proxy are in one list, each with its source and Revoke.
- The run's refusals are listed from its `GuardDecision` and `EgressDecision` events, with the rule, the count and the
  time.

## Tests

- View tests for both sources, and for a run with none.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- Merged from dogfood run `run-1798512331090-93` (`f008760d`, 4 commits, 3 review rounds, ~$3.52; zero
  `ask_incomplete_report` retries).
- Verified outside sandbox: `@collide/app` typecheck ok, `test/loop-view` 170/170, `egress_` 9/9, `guard_decision`
  12/12, `claude_adapter -- host_allows` 21/21, `names: ok`.
- Kept `active`: proxy hosts show no Revoke yet (`r3-A-2`), `host/src/phases.rs` starts phases with
  `containment: None` so no real run produces proxy/egress rows yet (see `ts-0344-cc`), and `hook` denials are
  labelled "Claude's sandbox" (`r3-A-1`).
