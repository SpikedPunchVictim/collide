---
id: ts-0341-fb
kind: task
status: done
title: "App: browser cases for a list that cannot be read and a list that is empty"
owners: []
links: []
---

## Goal

`ts-0309-ga`, `ts-0310-dt` and `ts-0311-nv` gave every list its four states and left out the browser cases. These
check, in Chrome over the fake owner, that a failed read says so and an empty list says what is missing.

## Success criteria

- A browser test can make any daemon method fail, from the page's first read or later, and let it answer again.
- The failed read is checked for the board, the plan, the Queue, the drawer, the changes, the diff, the settings, the
  packs, the agents, their usage, the endpoint and Share. Where the list has Retry, Retry reads it again.
- The empty list is checked for the proposals, the epic strip and the Epic box.

## Tests

- `app/browser/fake-list-states.spec.ts`.

### Built

- `app/browser/fake/main.tsx`: `collideFake.fail(method, words)`, and `fail=<method>` in the address for the first read.
- `app/browser/fake-list-states.spec.ts`: 13 tests.

### Remaining

- Not checked in the browser: a slow read, the run order and the snapshots that cannot be read, an empty Secrets tab,
  the endpoint with no client, and the drawer's empty lists. The unit tests cover their words.
- The screenshots of `s-states-queue` and `s-states-column` were not compared with the mock.
