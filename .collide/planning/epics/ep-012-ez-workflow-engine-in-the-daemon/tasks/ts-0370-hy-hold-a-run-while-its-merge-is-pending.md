---
id: ts-0370-hy
kind: task
status: done
title: "Hold a run as `integrating` while its merge is pending"
owners: []
links:
  - { type: blocked-by, to: ts-0369-dh }
---

## Goal

Support an `integrate` that answers `pending {url, head}` (0.4; R5).

## Success criteria

- The run is `integrating`, and the source's operations and after-steps wait. They run once the same `integrate`
  answers `merged {commit}`.
- The state survives a restart, and shows where the change waits.

## Tests

- A fake integrate that answers pending twice and then merged; a restart between.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- Merged from dogfood run `run-1798512330644-92` (`0a8d47ca`, 2 commits, 2 review rounds, ~$3.07; zero
  `ask_incomplete_report` retries).
- Verified outside sandbox: `integrating` + `steps` + `catalogue` + `guard_decision` 57/57, `names: ok`.
  Carry (`r2-A-1`, low non-blocking): if crashed between `step.pending` and moving to `integrating` and the next poll
  fails, `waiting_at` clears to `None`; fix before wiring daemon/UI to `Engine::integrate`.
