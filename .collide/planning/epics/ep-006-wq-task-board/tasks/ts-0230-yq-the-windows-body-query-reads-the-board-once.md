---
id: ts-0230-yq
kind: task
status: ready
title: "The window's body query reads the board once"
owners: []
links:
  - { type: blocked-by, to: ts-0229-ma }
---

## Goal

The window answers a `query` for the bodies of up to `MAX_BODY_IDS` tasks (`app/src/ui/page.ts`) well within its
10 s, on a board of any size. In `ts-0228-dw` it timed out twice for 12 bodies: `readBodies` (`app/src/ui/serve.ts`)
sends one `task.get` per id, the daemon serves them one at a time, and the plan pack's `get`
(`packs/plan/src/provider.ts`) scans the whole board for each, about 650 ms on the 12-task fixture in a debug build.

## Success criteria

- One scan of the board serves all the bodies of one query.
- A body is never older than its file: a get after an edit reads the edit.
- On the 12-task fixture, 12 bodies answer within 2 s in a debug build, and the time is recorded here with the time
  on a board of 200 tasks.

## Tests

- A query for 20 bodies makes one scan (a counting provider or pack test).
- A body edited between two gets comes back edited.

## Notes

- The builder measures first, then picks the smallest change that meets the criteria: a `task.get` for many ids
  with one provider call, a scan the pack keeps until the board changes, or bodies from the list the daemon holds.
  A protocol change touches `core/src/owner.rs` and its schemas.
- Why the daemon served the 12 calls one at a time is measured and written down, whichever change is made.
