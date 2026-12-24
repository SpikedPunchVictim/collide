---
id: ts-0406-nd
kind: task
status: ready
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
