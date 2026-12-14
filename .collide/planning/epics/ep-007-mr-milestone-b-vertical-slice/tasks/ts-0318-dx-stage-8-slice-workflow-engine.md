---
id: ts-0318-dx
kind: task
status: done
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

### Built

- `core/src/review_loop.rs`: implemented the 7-row `decide()` decision table and `evaluate_acceptance()` from
  `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` (`ReviewFinding`, `FindingVerdict`, `FindingDestination`,
  `AcceptanceItem`, `ReviewChainState`, `allow_more_rounds`, stopping strictly on blocking findings + acceptance
  never on finding counts).
- `core/src/engine.rs`: implemented all 7 Stage 8 engine functions, clearing every `engine: *` stub to 0:
  - `Engine::preview` (`workflow_check::validate`, `check_launch`, `check_adoption`, `resolve_implementations`,
    `accepts` source & field checks, role/adapter lookup and `refuse_unmet_capabilities`);
  - `Engine::start_run` and `Engine::adopt`;
  - `Engine::advance` (phase transitions, round counting, `ask_human` with cause, `PhaseOutcome::Stopped`/
    `Failed`/`Budget`, human & decision token validation);
  - `Engine::join_fanout` (waiting, ended, partial failures);
  - `Engine::run_workflow_ops` with step-budgeted, `catch_unwind`-guarded CEL `eval_workflow_when` (`when:`);
  - `check_read_only` (`HEAD` check and file diff excluding `phase_dir`).
- `core/tests/workflow_engine.rs`: end-to-end engine tests covering `collide/quick`, `collide/review`, all 7 rows
  of `decide()`, `evaluate_acceptance()`, `adopt`, `preview` refusals, `join_fanout`, `check_read_only`, and CEL
  `when:` evaluation.
