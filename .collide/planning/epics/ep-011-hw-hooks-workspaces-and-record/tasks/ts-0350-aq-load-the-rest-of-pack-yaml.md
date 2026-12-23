---
id: ts-0350-aq
kind: task
status: ready
title: "Load the rest of `pack.yaml`, with namespaced names"
owners: []
links: []
---

## Goal

Read roles, prompts, gates, `launch`, `workspaces`, `integrations`, `record` and `protectedPaths` from a pack into the
board's snapshot, so the runtime uses them.

## Success criteria

- Each key is loaded, namespaced by its pack, and shown by the pack check. A name declared twice in one namespace is
  refused.
- `metrics` and `experiment` are validated and not used.
- YAML hazards (`no`, `on`, a bare version number, a duplicate key) are refused or read as the schema says, with the
  line in the message.
- A task template that uses task text is refused at load.

## Tests

- Loader tests per key over fixture packs; one test per hazard.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
- Start by listing what `core/src/pack.rs` and `host/src/board_load.rs` already load; write only the missing part.
