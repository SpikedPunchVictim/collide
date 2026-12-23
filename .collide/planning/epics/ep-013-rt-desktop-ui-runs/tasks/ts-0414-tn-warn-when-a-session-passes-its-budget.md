---
id: ts-0414-tn
kind: task
status: ready
title: "Warn when an interactive session passes its budget"
owners: []
links:
  - { type: blocked-by, to: ts-0410-tx }
  - { type: blocked-by, to: ts-0413-sd }
---

## Goal

Show live cost for a take-over and a New session, from telemetry.

## Success criteria

- The track shows spend as it grows. Past the phase budget the Queue warns once, and the session goes on.
- Spend stays with the run across `/clear` and a new session id.

## Tests

- Scripted telemetry that crosses the budget, sent twice, and with a changed id.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
