---
id: ts-0429-af
kind: task
status: active
title: "Teach the in-app agent to query and arrange Tracks"
owners: []
links:
  - { type: blocked-by, to: ts-0403-bm }
  - { type: blocked-by, to: ts-0405-fy }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Give the Stage 6 tools the Tracks surface (0.11; owner, 2026-11-14).

## Success criteria

- `query` over runs returns id, task, status, workflow, start, total and wait seconds, spend and seconds per phase. A
  phase with no span has no value.
- `set_view` takes the run filters, the sorts with `phase:<name>`, and a clock window; over nine fixture runs,
  `phase:build` descending gives the known order, and a run with no build span sorts last.
- An unknown phase is refused with the known names. `show_groups` draws bands with the sort value; `highlight` and
  `open` work on runs and Queue items.
- A Tracks view saves with its filter and sort, and not its window.

## Tests

- Reducer and tool tests over the nine-run fixture, with no model and no browser.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
- Merged from `run-1798658777036-376` (`ef5861e4`, `c1`–`c3` `met`). Fixed Round 5 blocking finding `r5-1` post-merge (`revealedRunIds.has(each.id)` added to `openedOutsideLens` in `app/src/overview/OverviewPage.tsx`). Kept `active` for `c4` carry: saved Tracks view helpers (`savedTracksViewOf`, `saveTracksView`, `readSavedTracksViews`, `deleteSavedTracksView`, `tracksViewsKey`) have no UI callers outside `app/src/ui/` yet. Non-blocking carries: `r2-2`, `r4-3`, `r3-2`, `r3-3`, `r4-2`.
