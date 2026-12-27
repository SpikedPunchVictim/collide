---
id: ts-0573-ft
kind: task
status: done
title: "A failed or stuck run stands out in the list"
owners: []
links: []
---

## Goal

On an Overview row a failed run differs from a healthy one by a red dot and word. One that may be stuck has only a
bolder sentence, and its dot is that of a working run. Both are easy to miss.

## Success criteria

- A failed run has an icon of its own and its words in the failed colour. One that may be stuck has a warning icon and
  its words in the warning colour, and its border does not move as if all were well.
- Both can be told apart without colour, in light and in dark, and are said to a screen reader as words.
- A closed project section says how many of its runs failed or may be stuck.

## Tests

- Unit: the row of a failed, a stuck, a waiting and a working run. Browser: the same in light, dark and grey.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- `app/src/overview/RunRow.tsx` (`toneOf`) and `app/src/runs/working.ts`. Orange is for small marks and words only,
  never a background (`ts-0559-oc`).

### Built (2026-12-27)

- Updated `app/src/overview/RunRow.tsx` to draw distinct inline SVG icons for failed (crossed circle) and stuck (warning triangle) runs, colour the stuck message with `text-waiting`, and keep colour-independent words.
- Extended `OverviewSection` in `app/src/overview/model.ts` and section headers in `app/src/overview/OverviewPage.tsx` to report `failed` and `may be stuck` counts even when folded.
- Tests: `pnpm -r typecheck` and `app/test/loop-view.test.tsx` passed.
