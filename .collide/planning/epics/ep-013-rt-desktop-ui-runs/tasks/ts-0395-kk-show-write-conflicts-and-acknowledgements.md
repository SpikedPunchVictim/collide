---
id: ts-0395-kk
kind: task
status: ready
title: "Show write conflicts, waiting writes and acknowledgements on the Overview"
owners: []
links:
  - { type: blocked-by, to: ts-0389-zu }
  - { type: blocked-by, to: ts-0358-tu }
---

## Goal

Give every blocked write a card that says what to do.

## Success criteria

- A write conflict, a queued write, a busy root and unrecorded edits each show the file, the reason and their actions.
- An acknowledgement shows the config or pack change itself before its button.
- A card closes when its cause is gone, without a click.

## Tests

- One browser spec per kind on the fake owner.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
