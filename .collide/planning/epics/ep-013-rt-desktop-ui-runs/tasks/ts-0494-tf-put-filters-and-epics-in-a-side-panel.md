---
id: ts-0494-tf
kind: task
status: ready
title: "Put the Field's filters and epics in a side panel, so tasks come first"
owners: []
links: []
---

## Goal

Tasks are the first thing a person sees on the Field, with nothing stacked above them (owner, 2026-12-23). The Filters
and Epics sections sit over the board and take its height: at 800 by 600 no task was in view without a scroll. Move both
behind a floating pill, which opens a panel beside the board.

This replaces two earlier choices of the owner: the epic strip over the Field (revision 30, notes 58, 59 and 61) and the
filter bar that folds under its own header (`ts-0216-ve`).

## Success criteria

- The board's own row (its name, count, layouts and columns) and the first tasks are in view when the Field opens, at
  1280 by 900 and at 800 by 600, in every layout.
- A pill reads "Filters and epics", with the number of filters in use. It is at the right edge of the board, or just
  above the board at the left (owner, 2026-12-23: either works). Above, it shares the board's own row and adds no height.
  It covers no card's text or button, and stays in reach while the board scrolls.
- The pill opens a panel on its own side with everything the two sections hold today: the described filter, Epic, Where it
  stands, Comes from, Labels, search, Save as a view, the CEL, and the epic cards. In a wide window the board narrows
  beside it; in a narrow one the panel lies over the board.
- The board changes as a filter is picked, with the panel open. Filters in use show as small chips in the board's row,
  each removed with one press, so a filtered board never looks like the whole one with the panel closed.
- The panel starts closed. Whether it was left open is remembered.
- A task's drawer opens at the right: opening one closes a panel that is there too.
- By keyboard: a key opens the panel and focuses the search, Escape closes it, and focus goes back to the pill.
- The agent's tools that set a view, or highlight, still work with the panel closed.

## Tests

- View tests: the pill's count, the chips and their removal, and what is remembered.
- Browser cases: a task in view at both sizes on opening; pick an epic and a filter with the panel open; the drawer
  closes the panel; the keyboard path. The filter and epic specs go through the panel with their checks kept.

## Notes

- IMPLEMENTATION_PLAN.md: 0.11, the Field; Stage 6a, "Epics" (revision 30). Change both when this is built.
- Reuse `app/src/filters/` and `app/src/epics/EpicStrip.tsx`. `app/src/field/folds.ts` shows how a fold is remembered.
- Show the owner a picture of the pill and the panel, closed and open, before the specs are moved.
- Drawn in `docs/mockups/board.html`, the Field (note 111): both pills in the board's own row at the left, one panel
  open at a time. Asked for by the owner on 2026-12-23, who has yet to agree to the drawing.
