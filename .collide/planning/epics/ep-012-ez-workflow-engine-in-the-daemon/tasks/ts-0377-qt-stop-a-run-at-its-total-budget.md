---
id: ts-0377-qt
kind: task
status: done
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
- Merged from `collide/review-agy` run `run-1798577165620-907` (`1265161e`, `build` Helium -> `r1a` Neon + `r1b` Helium ->
  5 review/fix rounds). Fixed remaining `r5-1` (`on_phase_pause` and `apply_session_raise` compare `run_left` vs
  `role_left` when `!run_over && role_cap.is_some()`) and `r5-2` (`model_usage_since_last_result` in
  `report_with_result`).
- Verified outside sandbox: `file_run::` + `run_summary::` 32/32, `claude_adapter -- next_phase` 24/24, `names: ok`.
  Carry: end-to-end daemon parallel multi-model fan-out awaits `ts-0364-sb`.
