---
id: ts-0543-rt
kind: task
status: ready
title: "Retire the Tracks and Queue tabs"
owners: []
links:
  - { type: blocked-by, to: ts-0540-ov }
  - { type: blocked-by, to: ts-0542-wv }
---

## Goal

There is one place to watch a run and one to answer it. The two old tabs go once the Overview does all they did.

## Success criteria

- A table in this item names every control and state of Tracks and the Queue, and where each is now. None is dropped
  without the owner's word. A quick prompt and the running or finished filter (`ts-0532-rf`) are among them.
- The tabs are Tasks, Planning and Comms, and keys and links that led to the old tabs open the Overview on the same run
  or item.
- The two pages' code and the specs that only covered them are gone. The specs of the run flow go through the Overview.
- The agent's tools that name the `tracks` and `queue` surfaces still work, or refuse with what to call instead.
- Open items that say "Tracks" or "the Queue" as a page are read again and corrected.

## Tests

- Start, watch, answer and accept a run in the browser, by mouse and by keyboard, with no old tab.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. `Queue` stays the word for what waits, and `queue.list` stays in the protocol.
