---
id: ts-0551-gc
kind: task
status: done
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

### Built (2026-12-23)

- A run names its worktree in `host/src/leaving.rs` before accept or discard removes it. The corpus leaves a named
  worktree out of the checkouts, and drops what a source says it could not read there, whether the source said it by a
  notice or by a list that failed. A removal that fails takes the name out again.
- The dogfood's own cards left no reason in the log, so the tests make both ways it can happen, with a scripted source
  and a real run: `host/tests/adapters/claude/leaving_run.rs`.
- A worktree removed by hand is still reported, and so is a run's worktree before its review is answered.
