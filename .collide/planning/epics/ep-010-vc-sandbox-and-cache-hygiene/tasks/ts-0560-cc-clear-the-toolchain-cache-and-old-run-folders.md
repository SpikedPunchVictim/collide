---
id: ts-0560-cc
kind: task
status: review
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
