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
- Dogfooded via `collide/review-agy` (`run-1798629910890-299`, `92d42b20`), merged into local `main` and kept `active`. Verified: `claude_adapter -- run_preview` 7/7, `names: ok`, `@collide/app` typecheck + `run-preview` 15/15 + `runs-ui` 10/10. c2–c3 met; c1 `unverified` solely because `Phase::Script` is not runnable yet (`ts-0365-ce`), so `agentWork` badge cannot fire via live `run.preview` yet (schema, daemon, reducer, and view are wired and unit-tested).
