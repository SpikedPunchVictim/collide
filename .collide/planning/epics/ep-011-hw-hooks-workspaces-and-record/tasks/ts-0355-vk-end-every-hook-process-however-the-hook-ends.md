---
id: ts-0355-vk
kind: task
status: ready
title: "End every process a hook started, however the hook ends"
owners: []
links:
  - { type: blocked-by, to: ts-0351-ky }
---

## Goal

Leave no process behind after a hook's timeout, a stop or a killed daemon (0.2, 0.5; R5).

## Success criteria

- After a timed-out hook its `cleanup` runs and takes down servers that carry no `COLLIDE_RUN`, checked with `ps`.
- A hook running when the daemon gets SIGKILL is stopped, and none of its processes survives.
- Exit 2 from a child is not a veto; a missing result file is an error; `status` in the file wins over the exit code.
- `config` never shows in the environment (`ps -E`).

## Tests

- The executor tests above through the daemon, not only the library; an injection test whose control hook shells out
  on task text and trips it.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
