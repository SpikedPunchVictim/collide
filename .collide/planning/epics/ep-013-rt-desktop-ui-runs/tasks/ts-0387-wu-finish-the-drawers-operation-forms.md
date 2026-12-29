---
id: ts-0387-wu
kind: task
status: done
title: "Finish the drawer's operation forms, create and Record"
owners: []
links:
  - { type: blocked-by, to: ts-0358-tu }
---

## Goal

Offer every operation a source declares from the drawer, with create and Record.

## Success criteria

- Each declared operation has a form built from its schema, and a source without one shows no button for it.
- Record shows the files it will commit, and a busy root says why it waits.

## Tests

- Forms over a fixture source with one operation of each argument type.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
- Stage 6 built part of this. List what exists first, and close this item with that list if nothing is missing.
- Merged from dogfood run `run-1798507307571-90` (`fa93645c`, 4 commits, review r1 fixed `r1-A-1` prune recorded
  files from `unrecorded.rs`, `r1-A-2` allow empty required strings such as `section` for Unsorted, `r1-A-3` send the
  version a form was opened at).
- Verified outside sandbox: `@collide/app` typecheck ok, `test/drawer` 8/8 (223/223), `unrecorded` lib tests passed,
  `write_guard -- record_commits` 1/1, `names: ok`. Carry: clicking through the running desktop app was not run.
