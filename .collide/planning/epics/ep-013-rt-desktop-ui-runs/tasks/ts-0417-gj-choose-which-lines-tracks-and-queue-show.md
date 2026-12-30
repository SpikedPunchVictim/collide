---
id: ts-0417-gj
kind: task
status: done
title: "Choose which lines Tracks and the Queue show"
owners: []
links:
  - { type: blocked-by, to: ts-0405-fy }
---

## Goal

Build the Lines control (0.11; revision 22).

## Success criteria

- The selected line, all lines or a hand-picked set; the choice is kept.
- With two boards open and Tracks on one line, an item on the other still counts in the badge and in the hidden-items
  link, and `o` shows it without changing the control.

## Tests

- Reducer tests over two boards; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- Dogfooded via `collide/review-agy` (`run-1798638922122-977`, `790ef635`; `r1b` tripped read-only gate solely on untracked root `test-results/`, now gitignored in `30c41f6`). Merged into local `main` and fixed all 5 R1 findings (`r1-A-1`/`r1-B-1` `readAt === null` guard, `r1-A-2` clear `revealed` on choice/board change, `r1-A-3` reveal requested run across Lines filter, `r1-A-4`/`r1-B-2` empty-state wording, `r1-A-5`/`r1-B-3` `button-words.test.tsx`). Verified: typecheck ok, `lines-reducer`/`button-words`/`overview-model` 64/64, Playwright `fake-lines.spec.ts` + `fake-overview.spec.ts` 21/21.
