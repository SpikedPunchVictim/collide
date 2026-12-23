---
id: ts-0387-wu
kind: task
status: ready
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
