---
id: ts-0241-so
kind: task
status: ready
title: "Opening a board closes Settings"
owners: []
links: []
---

## Goal

In `ts-0223-mx` step 12 the owner opened the checkout as a board from the board menu while Settings was open. The
window kept showing Settings; the board's "Open a project" page (`FirstRunPage`, `app/src/firstrun/`) showed only
after they went back to the board. `Frame` (`app/src/frame/Frame.tsx`) keeps whether Settings is open in its own
state: a tab click closes it, but `look` in `App.tsx`, which opens a board, sets its tab and its first page, cannot.

## Success criteria

- Opening or switching to a board while Settings is open, by any way the board menu offers (a folder, a recent board,
  a new board), closes Settings and shows that board's page as it would from the board: "Open a project" for a new
  board, the Field for one already set up.
- Settings opens and closes as now otherwise: its own back, the Settings button and a tab click.
- A board that fails to open leaves Settings as it was, with the failure shown where it is shown now.

## Tests

- App unit: with Settings open, a board is opened, and Settings is closed and the board's page shows; a failed open
  leaves Settings open.
- Browser, fake owner: open Settings, open a folder from the board menu, and "Open a project" shows without a tab
  click.

## Notes

- Found in the owner's dogfood (`ts-0223-mx`, 2026-12-01). No new dependency.
