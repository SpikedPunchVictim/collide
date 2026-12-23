---
id: ts-0551-gc
kind: task
status: ready
title: "Show no Queue card when an accepted run's own folder is gone"
owners: []
links: []
---

## Goal

Accepting a run removes its worktree. Right after one accept in the dogfood (`ts-0358-tu`, 2026-12-23), the Queue showed
two "plan could not be checked" cards, which cleared by themselves. Nothing was wrong, and nobody could act on them.

## Success criteria

- Accepting or discarding a run raises no source check for the worktree that this removed.
- A checkout that goes away for another reason is still reported.
- A source that really fails while a run is accepted is still reported.

## Tests

- Host: accept and discard a run while its worktree is being listed; the two cases that must still be reported.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. Not reproduced yet: start with a failing test.
- The likely cause is a listing that was under way, or a watch, on the removed folder: see `forget_gone_checkouts`,
  `mark_source_stale` and `source_checks` in `host/src/corpus_service.rs`.
