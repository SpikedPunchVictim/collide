---
id: ts-0550-eb
kind: task
status: ready
title: "Bring back an earlier chat message with the up arrow key"
owners: []
links:
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

Send a changed version of a message without typing it again.

## Success criteria

- The up arrow key in an empty box brings back the last message. Pressing it again goes further back, and down comes
  forward to the empty box.
- Sending it is a new message. The earlier one stays as it was.
- With text in the box, the arrow keys move the cursor. Option with an arrow key still hops in the conversation.

## Tests

- Unit tests for the order. Browser cases: back, forward, edit and send; a box with text.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. Agreed by the owner on 2026-12-23 as a later addition to the shared chat.
