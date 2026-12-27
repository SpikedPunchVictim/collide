---
id: ts-0569-wk
kind: task
status: ready
title: "Key 3 goes to what waits, also on the Overview"
owners: []
links:
  - { type: blocked-by, to: ts-0566-rw }
---

## Goal

Key 3 is "Show what waits for you". It opens the Overview, which now arrives on what has waited longest. Pressed while
already on the Overview it does nothing.

## Success criteria

- On the Overview, 3 opens the row that has waited longest, on its "Needs you" tab, and moves the focus to it.
- It unfolds that project's section, and leaves Full view of another run. A filter that hides the row is said, not
  cleared.
- With nothing waiting it says so and moves nothing.

## Tests

- Unit: the action from the Overview and from another page. Browser: 3 with another row open, with its section folded,
  and with nothing waiting.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- `app/src/frame/actions.ts` maps `show-waiting` to the page only. The arrival rule is in
  `app/src/overview/OverviewPage.tsx` (`ts-0566-rw`).
