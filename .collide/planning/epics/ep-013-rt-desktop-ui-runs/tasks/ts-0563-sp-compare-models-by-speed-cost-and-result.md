---
id: ts-0563-sp
kind: task
status: done
title: "Compare models by speed, cost and result"
owners: []
links:
  - { type: blocked-by, to: ts-0562-us }
---

## Goal

A person picks a model for a phase from how it did on their own runs, tokens per second included (owner, 2026-12-26).

## Success criteria

- For one phase at a time, each model shows its tokens per second (the usual and the normal range), the time to a first
  answer, the time and cost of a step, how often a step passed first time, and how many steps that is from.
- Tokens per second is the output tokens over the time the model was writing. Waits and tools are not in it.
- A model with fewer than ten steps is never called best. A figure an agent does not report is said to be missing.
- "Use for Build" sets the model of that phase from the next run. A run that is going keeps its model.

## Tests

- The speed and its range from stored rows, with rows that have no model time.
- One browser case: sort by speed, use a model for a phase, and see it in the workflow.

## Notes

- `model_time_ms` and the tokens are stored with each usage row. The time to a first answer is not recorded yet: find
  first what each agent reports, and whether its model time includes the wait for the first token.
- Drawn in `docs/mockups/board.html`, note 112, Compare models.

### Progress (2026-12-27)

- Added `compareModels` and `MIN_STEPS_FOR_BEST = 10` in `app/src/runs/usage.ts` (median tokens/sec over `model_time_ms` excluding waits/tools, range, avg cost, pass rate, missing times excluded; `app/test/usage-metrics.test.ts` passed).
- Mounted Compare models table in the `StatusBar` Usage tab with `"Use for Build"` wired to `workflow.set_phase_model` daemon RPC (`workflow.get_phase_models`, persisted in `phase_models.json`; tested in `host/tests/grants_and_models.rs`).
- Surfaced preferred phase models in `LaunchDialog.tsx` via `workflow.get_phase_models` and applied `phase_models.json` `"build"` preference as the default alias for newly launched runs in `host/src/file_run.rs` (`load_preferred_phase_model`, never altering running phases).
- Remaining: record time-to-first-answer and browser spec.

### Done (2026-12-28)

- Merged dogfood run `run-1798477926021-142` (`ccde7fd1`, `1e07230c`, `fdb6497d`, `17e3b07d`, `f134978e`, 11 phases / 3 rounds + `cfix` + `acc`, ~$5.38) adding `ttft_ms` recording across `core`/`acp`/`claude`/`metrics`/`metrics_store`/`usage_query`/`store`, rebuilding `CompareModels` in `UsagePanel.tsx` + `usePhaseModels.ts` with phase picker, median+range tokens/sec, TTFT, step cost/time, pass-first-time rate, `>=10` step `"best"` gate, and per-phase preferences copied into new launches only.
- Carries: Claude's `duration_api_ms` denominator includes per-call TTFT wait (`c2`, disclosed in UI footnote); running `fake-status-bar.spec.ts` and checking live launch model in the built app (`c1`, `c3`, `c4`); partial-step sums lack `"at least"`; pass rate counts running/unaccepted runs as not passed (`r1-A-3`).
