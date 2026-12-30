---
id: ts-0447-mw
kind: task
status: done
title: "Import a repo's past Claude sessions as a baseline"
owners: []
links:
  - { type: blocked-by, to: ts-0443-yp }
---

## Goal

Read past transcripts, when the person asks, for figures only (0.13).

## Success criteria

- It is off until asked for, says which folder it reads, and can be removed whole.
- Repeated usage rows count once. An imported session shows the same figures as a run, marked as imported.
- The store holds no prompt, reply or tool text (seeded strings).

## Tests

- Fixture transcripts with repeated rows, a torn line and an unknown record.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9c: Metrics, import, compare and export.
- Merged from `run-1798649682752-982` (`8175eb2e`, outcome `closed`, all 3 acceptance criteria `met`). Non-blocking follow-up note from acceptance: add a `Daemon::start` + `OwnerClient` round-trip test for `board.imports`, `board.import_sessions`, and `board.remove_imports`.
