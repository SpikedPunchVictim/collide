---
id: ts-0370-hy
kind: task
status: ready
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
