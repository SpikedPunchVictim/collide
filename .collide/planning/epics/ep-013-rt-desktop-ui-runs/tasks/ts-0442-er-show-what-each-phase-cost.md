---
id: ts-0442-er
kind: task
status: active
title: "Show what each phase cost in tokens, time and memory"
owners: []
links:
  - { type: blocked-by, to: ts-0403-bm }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Show the metrics Collide already records, with no pack (0.13).

## Success criteria

- A run shows tokens, cache hit rate and cost labelled API-equivalent; active time apart from waiting; time per tool
  and command.
- It shows CPU time and peak memory per phase from the shim's exit totals, and disk per workspace.
- A figure that was not recorded is shown as unknown, never as zero.
- The figures equal those of `pnpm dogfood` for the same run.

## Tests

- A fixture run with known totals; one with parts missing.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.

### Progress (2026-12-27)

- Added `summarizePhaseCost` in `app/src/runs/usage.ts` (API-equivalent cost label, cache hit rate, missing values kept `null`, never zero; `app/test/usage-metrics.test.ts` passed).
- Rendered `<dl aria-label="Phase cost">` strip in `PhaseDigest` (`app/src/runs/PhasePanel.tsx`) showing API-equivalent cost, `Wall:` duration, and `unknown` for unrecorded fields.
- Wired `owner.rpc('run.record', { run })` inside `PhasePanel` using `summarizeRecordedCalls` (tokens, cache hit, `Active` from `model_ms`, per-call `Wait` from `wall_ms - model_ms`; clears on run switch; `app/test/phase-digest.test.tsx`).
- Remaining: per-phase token breakdown once `RecordedCall` carries phase, CPU/peak-memory/workspace exit totals, and `pnpm dogfood` parity check.
