---
id: ts-0463-jg
kind: task
status: done
title: "Keep a queue for each interactive session"
owners: []
links:
  - { type: blocked-by, to: ts-0458-qm }
  - { type: blocked-by, to: ts-0409-wr }
---

## Goal

Build the daemon-held queue and its commands (0.11; revision 35).

## Success criteria

- `collide queue add`, `done` and `list` act on the caller's own session only; none can name another.
- `done` marks the entry and leaves the task's status as it was. An empty queue ends no session. The queue survives a
  restart.

## Tests

- The store; the caller's session over fake process trees; both commands from a run's agent.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Merged from `run-1798708024239-510` (`c0cb79d2`, outcome `closed`, both acceptance criteria `met`).
