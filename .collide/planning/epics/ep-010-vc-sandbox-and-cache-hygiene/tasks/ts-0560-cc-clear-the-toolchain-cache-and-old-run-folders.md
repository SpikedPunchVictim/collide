---
id: ts-0560-cc
kind: task
status: done
title: "Clear the toolchain cache and old run folders from the app and the command line"
owners: []
links:
  - { type: raised-by, to: sp-0015-dg }
---

## Goal

A person can see how much disk Collide uses for each board and free it, without finding the folders by hand. The cache
reached 32 GB in the dogfood, and folders of runs from November were still there in December.

## Success criteria

- A board's toolchain cache and the folders of its runs that are over are listed with their sizes, in Settings and by a
  command.
- Each can be cleared after a confirmation that says what goes. A live run, and a run whose work is not merged or
  discarded, is refused with the reason.
- The next run makes the cache again.

## Tests

- Host: clear a cache, refuse with a live run, refuse a run folder with unmerged work.
- One browser case: list, confirm, cleared.

## Notes

- `toolchain_cache::clear` exists and nothing calls it. `ensure` makes the cache again. `workspace.remove` is served.

### Done (2026-12-28)

- Merged dogfood run `run-1798485526202-862` (`5f501567`, `1fb67ae3`, `454dd115`, `9f0c9085`, `0f6ce3c2` — 29 files, +2,041 lines) adding `workspace.disk`/`workspace.clear` RPCs, `host/src/disk_cli.rs` (`collide disk`), `host/src/file_run/storage.rs`, `app/src/settings/StorageTab.tsx`, `host/tests/workspace_disk.rs` (7/7), and `app/browser/fake-settings.spec.ts`.
- Applied round 3 adjudication fixes: `r3-A-1`/`r3-A-2` (on `resume_disk` `Halt::Refused`, keep `context.json`, release `InUse`, pause as `PauseCause::Disk`, restore Queue item) and `r3-A-3` (clarified confirmation wording in `StorageTab.tsx` and `disk_cli.rs` that leftover worktree folders are removed too).
- Carries: run `app/browser/fake-settings.spec.ts` end-to-end.
