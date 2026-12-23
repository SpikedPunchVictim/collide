---
id: ts-0381-mj
kind: task
status: ready
title: "Catch up after Collide was closed or the Mac slept"
owners: []
links:
  - { type: blocked-by, to: ts-0372-qr }
  - { type: blocked-by, to: ts-0354-dn }
---

## Goal

Compare what changed while the daemon was away before anything starts (0.2; revision 22).

## Success criteria

- A waiting run's changed task is marked, a removed task's item closes as gone, a deleted folder is `prunable`, and
  there is one notification.
- A fake wake after a long sleep runs the same catch-up.
- Until it ends nothing starts, no queued write applies, a surviving run's next phase waits and the reaper takes
  nothing.
- A source that fails to sign in closes nothing and raises one Queue item. A clock set backwards still checks.

## Tests

- One test per criterion with a fake source and clock.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
