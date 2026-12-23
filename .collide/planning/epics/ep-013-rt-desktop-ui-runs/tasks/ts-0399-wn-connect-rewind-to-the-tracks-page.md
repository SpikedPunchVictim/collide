---
id: ts-0399-wn
kind: task
status: ready
title: "Connect rewind to a run's checkpoints"
owners: []
links: []
---

## Goal

Let a person rewind a paused run from its checkpoints on Tracks. `host/src/rewind.rs` is tested and has no caller; the
Tracks page draws checkpoints (read in the code, 2026-12-23).

## Success criteria

- Rewind to a checkpoint asks first and names what will be undone; it is offered only while the run is paused or
  waiting.
- A safety ref keeps the state before it, and the page says how to get back.
- A run's agent is refused.

## Tests

- A daemon test for the method, its refusals and the safety ref; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
