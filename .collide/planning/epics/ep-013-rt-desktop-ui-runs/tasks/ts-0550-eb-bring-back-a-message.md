---
id: ts-0550-eb
kind: task
status: done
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
- Merged from `collide/review-agy` run `run-1798580318895-909` (`390b6bb0`, 32 min, `build` Helium -> `r1a` Neon + `r1b`
  Helium -> 3 Helium review rounds -> `acc` Helium; all 3 criteria `met`).
- Verified: `@collide/app` typecheck ok, `chat-turns.test.ts` 12/12, `restyle-parts.test.tsx` 34/34 (updated reduced-motion
  regex for `::backdrop`), `browser/fake-chat.spec.ts` 20/20.
