---
id: ts-0428-ys
kind: task
status: ready
title: "Take one real Orchard task to `in_review` (owner)"
owners: []
links:
  - { type: blocked-by, to: ts-0427-xy }
  - { type: blocked-by, to: ts-0418-yz }
  - { type: blocked-by, to: ts-0121-xp }
---

## Goal

Milestone B's acceptance: one real task through the pack, with Collide as the lead.

## Success criteria

- The task reaches `in_review`, with its status moves and round records committed by `record` on the base branch.
- Every `ask_human` has its cause, and none comes from Collide's own policy.
- The prototype board shows the run lit while it runs.
- Timings and causes are in a spike folder under `.collide/planning/spikes/`.

## Tests

- The record itself.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
- The owner's item: it runs real models in the owner's repo and needs a cap.
