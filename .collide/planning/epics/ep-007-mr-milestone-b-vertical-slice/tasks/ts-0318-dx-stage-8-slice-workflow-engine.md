---
id: ts-0318-dx
kind: task
status: ready
title: "Stage 8 slice: workflow engine for collide/quick and collide/review"
owners: []
links:
  - { type: blocked-by, to: ts-0317-qn }
---
## Goal

Build the Stage 8 workflow engine slice required to drive real tasks through the built-in `collide/quick` and
`collide/review` workflows (and fixture review-loop / PR-CI packs), replacing the temporary `quick_run.rs` sequence.

## Success criteria

- Supports phase kinds `agent`, `fanout` (including identical-model `A`/`B` pairs), `script`, `wait`, and `human`,
  with `then:` transitions, CEL `when:`, round counting, `start_head`/`end_head`, `history[]`, and `readOnly` /
  `protectedPaths` checks.
- Executes lifecycle `on_start` and `on_end` provider `apply` ops with `record`, firing `phase.before_start`,
  `phase.after_end`, and `task.before_status` points.
- Writes intent and outcome events around side-effect steps (`apply`, push, `integrate`) so restart checks world
  state and never retries blind.
- Built-in `collide/quick` and `collide/review` (following `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` `decide()`
  table, blocking test, closing fix, acceptance check, and `ask_human` causes) pass end-to-end against fake
  adapters/gates and run cleanly on a real task via CLI.

## Tests

- Engine transition-table tests covering `collide/quick`, `collide/review` (every row of `decide()`), fan-out join
  and failure, `readOnly` violation, `wait` polling/timeout, `unverified` gate hold, and SIGKILL crash-recovery
  between intent and outcome events.
- Clears Stage 8 engine stubs (`engine: run preview`, `engine: start run`, `engine: transition`, `engine: fan-out join`,
  `engine: read-only check`, `engine: adopt run`, `engine: workflow ops`).

## Notes

- See `IMPLEMENTATION_PLAN.md` Stage 8 and `docs/REVIEW_STRATEGY_BEST_PRACTICES.md`.
- Keep the slice focused on running single-task `collide/quick` and `collide/review` cleanly; group runs and
  Autopilot remain Stage 11.
