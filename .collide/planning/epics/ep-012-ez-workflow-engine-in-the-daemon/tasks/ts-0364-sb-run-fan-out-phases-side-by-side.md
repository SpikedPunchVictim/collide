---
id: ts-0364-sb
kind: task
status: ready
title: "Run a fan-out's instances side by side, with sandboxes"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
  - { type: blocked-by, to: ts-0354-dn }
---

## Goal

Run a `fanout` phase's instances in the daemon and join them.

## Success criteria

- Three instances with different prompts run in separate workspaces, and the next phase sees all three artifacts.
- Two instances of one model both run, labelled `A` and `B`. One failing instance follows the declared rule.
- A sandbox is made and discarded only for the instances that ask for one.
- Usage, time and state are kept per instance, and a restart mid-fan-out joins what finished.

## Tests

- Daemon tests with fake adapters for each case.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- `join_fanout` exists in the engine. `host/src/adapters/readonly_reviewer.rs` (Codex, Gemini) has no caller; make it
  usable as a fan-out reviewer here, tested with its fake CLI only.
