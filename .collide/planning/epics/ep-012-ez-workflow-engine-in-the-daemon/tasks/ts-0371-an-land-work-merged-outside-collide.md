---
id: ts-0371-an
kind: task
status: done
title: "Land a task whose work is merged outside Collide"
owners: []
links:
  - { type: blocked-by, to: ts-0370-hy }
---

## Goal

Support `landing: observed` and the landed rule (0.4; revision 22).

## Success criteria

- A merge, a rebase and a squash of a branch each land its task.
- A merged range that touches `protectedPaths` raises a Queue item.
- Work that never lands raises a Queue item rather than staying silent.

## Tests

- Real git repos for the three ways to merge, and one near miss that must not land.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- Dogfooded via `collide/review-agy` (`run-1798604318243-915`, `5dfe6a7a`); c1–c3 all met at the Stage 8 library boundary (same boundary as `ts-0370-hy`). Verified: `collide-core` 6 suites 155/155, `collide-host --test observed_landing` 6/6, `names: ok`. Daemon-wiring carries before calling `observe_branch`/`observe_landing` from daemon/CLI/Queue: `r1-A-2`/`r1-B-2`/`r2-R-2`/`r1-A-4`/`r1-A-5`/`r1-B-3`, `id_slug` collisions (`r2-R-3`/`r2-A-2`), and unguarded `git.clone()` fallback when `worktree: Some(_)` and `git_dir: None` (`r1-A-3`/`r1-B-1`/`r2-A-1`).
