---
id: ts-0475-sp
kind: task
status: ready
title: "Land a fully checked run without a person's review"
owners: []
links:
  - { type: blocked-by, to: ts-0473-yj }
  - { type: blocked-by, to: ts-0363-by }
---

## Goal

Build `autoLand` (0.7; revision 25; note 43).

## Success criteria

- A run under Autopilot lands when its outcome is named, it reached no `ask_human` or `human` phase, every gate
  answered `ok`, no required checklist item is open and acceptance found every item met. The record names Autopilot
  and who turned it on.
- Each of those missing makes it wait for review, as does the checkbox turned off.
- Load refuses `autoLand` with a `human` phase, no `readOnly` role or no acceptance phase, with the reason.
- Outside Autopilot nothing lands unreviewed.

## Tests

- One test per condition, each failing alone.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
