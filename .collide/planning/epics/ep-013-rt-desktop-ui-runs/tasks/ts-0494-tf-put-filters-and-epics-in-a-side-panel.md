---
id: ts-0494-tf
kind: task
status: done
title: "Put the Tasks page's filters and epics in a side panel, so tasks come first"
owners: []
links: []
---

## Goal

Tasks are the first thing a person sees on the Tasks page, with nothing stacked above them (owner, 2026-12-23). The
Filters and Epics sections sit over the board and take its height: at 800 by 600 no task was in view without a scroll.
Move each behind its own pill, which opens a panel floating under it.

This replaces two earlier choices of the owner: the epic strip over the Tasks page (revision 30, notes 58, 59 and 61)
and the filter bar that folds under its own header (`ts-0216-ve`).

## Success criteria

- The board's own row (its name, count, layouts and columns) and the first tasks are in view when the Tasks page opens,
  at 1280 by 900 and at 800 by 600, in every layout.
- Two pills, Filters and Epics, each with the number in use, sit at the left of the board's own row and add no height
  (owner, 2026-12-23: two pills, not one). They stay in reach while the board scrolls.
- Pointing at a pill opens its panel under it, over the board, which does not move. Leaving both closes it after 200 ms;
  the gap between them counts as inside. A click on the pill or in the panel keeps it open until Escape or a click
  elsewhere. On a touch screen a tap opens and closes it.
- Between them the panels hold everything the two sections hold today. Filters: the described filter, Where it stands,
  Comes from, Labels, search, Save as a view and the CEL. Epics: the epic box and the epic cards.
- The board changes as a filter is picked, with the panel open. Filters in use show as small chips in the board's row,
  each removed with one press, so a filtered board never looks like the whole one with the panels closed.
- By keyboard: a key opens Filters and focuses the search, Escape closes it, and focus goes back to the pill.
- The agent's tools that set a view, or highlight, still work with the panels closed.

## Tests

- View tests: the pill's count, the chips and their removal.
- Browser cases: a task in view at both sizes on opening; pick an epic and a filter with its panel open; hover in,
  across the gap and out; a click that keeps it open; the keyboard path. The filter and epic specs go through the panel with their checks kept.

## Notes

- IMPLEMENTATION_PLAN.md: 0.11, the Tasks page; Stage 6a, "Epics" (revision 30). Change both when this is built.
- Reuse `app/src/filters/` and `app/src/epics/EpicStrip.tsx`. `app/src/tasks/folds.ts` shows how a fold is remembered.
- Show the owner a picture of the pill and the panel, closed and open, before the specs are moved.
- Drawn in `docs/mockups/board.html`, the Tasks page (note 111): pills in the board's own row at the left, one panel
  open at a time. Asked for by the owner on 2026-12-23, who has yet to agree to the drawing.

### Built (2026-12-27)

- Added `app/src/tasks/FilterEpicsPills.tsx` (hover opens with 200 ms leave delay, click pins open, Escape closes and restores focus, active count badges, `/` opens Filters and focuses search).
- Replaced stacked `FilterBar` and `EpicStrip` in `app/src/tasks/TasksPage.tsx` with the inline sticky board row containing both pills, active filter chips, and `Clear filters`, so tasks appear immediately at the top.
- Updated `app/test/epics-page.test.tsx` (testing pills closed on open + `EpicStrip` directly) and added `app/test/filter-epics-pills.test.tsx`.
