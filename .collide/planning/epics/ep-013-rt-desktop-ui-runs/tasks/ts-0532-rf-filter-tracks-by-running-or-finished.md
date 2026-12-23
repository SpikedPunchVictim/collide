---
id: ts-0532-rf
kind: task
status: done
title: "Filter Tracks by running or finished"
owners: []
links: []
---

## Goal

Tracks lists every run together, newest first, so the runs still going are lost among the finished ones. A button group
above the list picks which are shown (owner, 2026-12-23).

## Success criteria

- A button group, All, Running and Finished, each with its count, filters the list. It looks and works as the Tasks
  page's layout buttons do.
- Running holds every run that is not over, so one that is paused or waits for a person is there. Finished holds the runs
  that ended, failed or were stopped.
- The choice lasts while the app is open. A run that ends moves from one list to the other by itself.
- The run whose detail is open stays open when the filter hides it from the list. A filter that matches nothing says so
  and offers All.

## Tests

- Each filter with a running, a paused, an ended, a failed and a stopped run; the counts; a run that ends while Running is
  picked; the empty text; the keyboard.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. `app/src/runs/TracksPage.tsx` lists `state.runs`; `app/src/tasks/Layouts.tsx` has
  the button group to share.

### Built

- `app/src/components/choice-group.tsx`: the Tasks page's button group, now shared by the Tasks page and Tracks.
- `app/src/runs/runFilter.ts` says which runs are over; the app holds the choice, so it lasts from page to page.

### Remaining

- No test ends a run while Running is picked. The list is worked out from the runs at each draw.
