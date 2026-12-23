---
id: ts-0367-jn
kind: task
status: ready
title: "Hold a run at `human` phases, `ask_human` and unverified gates"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
---

## Goal

Let the engine hold a run for a person and take the answer back.

## Success criteria

- A `human` phase takes one of its tokens and carries its `show:` list.
- `ask_human` records its cause: the decision's token, a budget, or an agent's stop-and-report.
- An `unverified` result holds the run with no fix phase started; retry, proceed and stop each work, and a retry after
  the fake environment is back passes.
- The hold and its answer survive a daemon restart.

## Tests

- Each hold, each answer and the restart, through the daemon.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
