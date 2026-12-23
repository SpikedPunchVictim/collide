---
id: ts-0458-qm
kind: task
status: ready
title: "Tell the Desk from the CLI and from a run's agent"
owners: []
links: []
---

## Goal

Classify a caller as the Desk by its process tree (0.2).

## Success criteria

- The Desk, the CLI and a run's agent are told apart over fake process trees. A process with both markers is a run's
  agent.
- A person-only operation from the Desk becomes a Queue confirmation, never an act.
- A marker set by hand in the environment does not make a caller the Desk.

## Tests

- A table of process trees, a reused process id among them.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Moved up to follow Tracks (owner, 2026-12-23), so it no longer waits for the dogfood.
