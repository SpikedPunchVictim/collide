---
id: ts-0443-yp
kind: task
status: done
title: "Find where a phase's context was wasted"
owners: []
links:
  - { type: blocked-by, to: ts-0442-er }
---

## Goal

Show context per phase with the seven detectors of 0.13.

## Success criteria

- Start weight, peak, compactions and cold returns show per phase.
- Each detector has a fixture it fires on and one it does not, and says what it would save and how that was worked
  out.

## Tests

- Two fixtures per detector.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
- Dogfooded via `collide/review-agy` (`run-1798641969589-979`, `498b7aae`); c1–c2 both met. Verified: `agent_events` 42/42, `run_record::` 19/19, `metrics_store`+`tool_calls` 31/31, `claude_adapter -- tool_results` 10/10, `names: ok`, `@collide/app` typecheck + `context-detectors`/`phase-digest`/`tracks`/`runs-ui`/`runs-export` 47/47.
