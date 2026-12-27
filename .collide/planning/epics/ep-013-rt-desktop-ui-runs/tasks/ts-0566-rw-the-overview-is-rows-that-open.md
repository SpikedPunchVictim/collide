---
id: ts-0566-rw
kind: task
status: ready
title: "The Overview is full-width rows that open in place"
owners: []
links:
  - { type: blocked-by, to: ts-0565-mn }
---

## Goal

The Overview has no list at the left. The whole page is rows of runs, in a section for each project, and a row opens
where it is to show the run's tabs and details. The owner chose this from the mock on 2026-12-26.

## Success criteria

- A closed row says the task, the model and the branch, where the run stands, its steps, its time and its cost. The
  model is the one at work now, or every model of a run that is over.
- One row is open at a time, and pressing it again closes it. The page opens on the run the person chose, else on the
  one that has waited longest.
- An open row has tabs. What waits comes first; then Output, Workflow and Details.
- The open row's title stays in view while its details scroll. Full view gives one run the whole page, and Escape or
  "Back to all runs" leaves it.
- An answer that leaves nothing on a run says so under its row and opens the one that has waited longest.
- What belongs to no run is a row too. Nothing is cut off at 800 wide.

## Tests

- Unit: a model's words, and the models of a run that works and of one that is over.
- Browser: opening and closing, the tabs, Full view, the page after an answer, and three widths.

## Notes

- Drawn in `docs/mockups/board.html`, note 114. The mock's "What it did" and "Changes" tabs wait for a run's own words
  about its work (`ts-0561-lk`).
