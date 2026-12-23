---
id: ts-0382-rg
kind: task
status: ready
title: "Adopt a run at a named phase and round"
owners: []
links:
  - { type: blocked-by, to: ts-0363-by }
---

## Goal

Let a run that began outside Collide go on inside it (0.7).

## Success criteria

- A run adopted at `review`, round 3, in an existing workspace continues from there, with round numbers going on.
- A phase, round or workspace that does not fit is refused with the reason.

## Tests

- The engine's `adopt` through the daemon and the CLI; each refusal.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
