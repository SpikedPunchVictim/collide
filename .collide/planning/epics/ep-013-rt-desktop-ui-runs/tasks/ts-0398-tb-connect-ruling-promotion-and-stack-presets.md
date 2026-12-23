---
id: ts-0398-tb
kind: task
status: ready
title: "Connect ruling promotion and the stack presets banner"
owners: []
links: []
---

## Goal

Make two finished parts reachable. `PromoteRulingDialog` with `host/src/promote_ruling.rs` (`ts-0331-jy`), and
`StackPresetsBanner` with `host/src/stack_presets.rs`, have no caller (read in the code, 2026-12-23).

## Success criteria

- Dismissing a finding or answering a question offers Add to instructions; the dialog shows the text and the file, and
  only a person's confirm writes it.
- The first-run page shows the presets found in the repo, with the source of each.
- Both go through new, versioned protocol methods.

## Tests

- Daemon tests for both methods, with an agent's call refused; browser specs on the fake owner.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
