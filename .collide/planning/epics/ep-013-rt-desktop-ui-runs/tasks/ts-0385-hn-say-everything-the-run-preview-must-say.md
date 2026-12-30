---
id: ts-0385-hn
kind: task
status: active
title: "Say in the run preview what will run and what is refused"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
---

## Goal

Complete the run preview (0.11, 0.3).

## Success criteria

- It shows the implementations, each accepted task and the reason for each refused one, the start folder, the flagged
  user hooks, a redirected model endpoint, the dev and `agentWork` badges and the two `claude` version chips.
- It lists the phases the engine will run, never a phase that will not run.
- Every shown line comes from `run.preview`; the app computes none.

## Tests

- Reducer and view tests for each line, present and absent.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
