---
id: ts-0377-qt
kind: task
status: ready
title: "Stop a run at its total budget"
owners: []
links:
  - { type: blocked-by, to: ts-0367-jn }
---

## Goal

Add a run's total to the per-phase budgets.

## Success criteria

- `--max-budget-usd` is passed per role. A run over its total goes to `ask_human` with cause budget; raising it goes
  on, and stopping ends it.
- The total counts every phase, instance and resumed session once.
- A pack's own budget is a `launch` parameter in the prompt, not counted by Collide.

## Tests

- Fake usage that crosses the total in the second phase and inside a fan-out.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
