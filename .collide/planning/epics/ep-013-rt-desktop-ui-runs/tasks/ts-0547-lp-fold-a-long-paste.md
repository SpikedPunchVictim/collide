---
id: ts-0547-lp
kind: task
status: done
title: "Fold a long paste in a chat message"
owners: []
links:
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

A pasted log should not bury the words around it.

## Success criteria

- Pasting many lines puts a chip in the message, such as "Pasted 240 lines". It opens to show the text, and can be
  taken out or turned back into plain text.
- The agent gets the whole text. The sent message shows the same chip.
- A short paste stays plain text.

## Tests

- Browser cases: a long and a short paste; open, take out, turn back; what is sent.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. Agreed by the owner on 2026-12-23 as a later addition to the shared chat.
- Merged from `collide/review-agy` run `run-1798585427201-911` (`a9e8daad`, 25 min, `build` Helium -> `r1a` Neon + `r1b`
  Helium -> `fix` -> `review` Helium -> `acc` Helium; all 3 criteria `met`, including real Chrome clipboard `Meta+V`).
- Verified: `@collide/app` typecheck ok, `chat-paste` 7/7, `chat-turns` 12/12, `fake-chat.spec.ts` 27/27,
  `fake-output.spec.ts` 4/4.
