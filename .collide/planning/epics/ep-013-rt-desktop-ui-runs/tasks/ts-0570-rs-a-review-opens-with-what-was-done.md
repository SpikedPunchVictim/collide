---
id: ts-0570-rs
kind: task
status: done
title: "A review opens with what the agent did and which checks ran"
owners: []
links: []
---

## Goal

A review shows files, a cost and buttons. It does not say what the agent did, or whether tests passed, so a person has
little to decide with.

## Success criteria

- The review opens with "What it did": the agent's own report, marked as the agent's words. A run of several phases
  uses the report of the phase that built.
- Below it are the checks. Only a check that Collide ran itself is shown as passed or failed. What the agent says of its
  tests stays in its words. With no check run, the review says so.
- A failed check, or one that did not run, comes before those that passed, with an icon and words. The button then reads
  "Accept it anyway".
- Accept, Send it back and Discard stay in view while a long review scrolls, and cover nothing that has the focus.

## Tests

- Unit: a report, no report, several phases; checks that passed, failed and did not run, and none at all.
- Browser: a long review keeps its buttons in view, in light and dark and at 800 wide.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- Drawn in `docs/mockups/board.html` (note 113; samples `ov-review` and `ov-review-bad`).
- The record keeps a report for a run of one phase only (`app/src/runs/RunDetail.tsx`). Collide runs no gates in the
  daemon before `ts-0368-qu`, so until then the checks part says that none ran. Do not wait for it.
- "Look here first" is `ts-0561-lk`, and goes between the two.

### Built (2026-12-27)

- Added "What it did" (marked as the agent's own words) and "Checks" sections at the top of `ReviewItem` in `app/src/loop/Queue.tsx`, with pure ordering helpers in `app/src/loop/review.ts` (failed and unrun checks first, switching the button to "Accept it anyway").
- Made the Accept and Discard action bar sticky (`sticky bottom-0 z-10 border-t bg-card py-2.5`) so actions stay visible while scrolling a long review.
- Tests: `app/test/review-summary.test.ts` and `app/test/loop-view.test.tsx` passed.
