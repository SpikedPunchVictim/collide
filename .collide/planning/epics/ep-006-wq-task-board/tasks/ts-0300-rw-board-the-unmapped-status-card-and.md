---
id: ts-0300-rw
kind: task
status: ready
title: "Board: the unmapped-status card and column"
owners: []
links:
  - { type: blocked-by, to: ts-0299-uk }
---

## Goal

The app shows the unmapped-status check as a Queue card, and shows an unmapped status's column as its own, marked.
The mock is approved: note 108 of `docs/mockups/board.html` (owner, 2026-12-08, mock round 16).

What exists. `ts-0299-uk` gives the Queue item (`QueueKind::StatusCheck`). The app draws the Queue and the board's
columns by status or by category (plan 0.10, "Board columns by status or category"). The mock
`docs/mockups/board.html` has the GitHub pack's `source_check` cards (stale auth and network) and the first-run
checks, and shows no unmapped Status column and no status-check card (searched "unmapped", "Projects", "draft").

What this adds (plan: Stage 6c last criterion; 0.10, "A status no one mapped").
- The mock: note 108, scenarios `s-unmapped` (the Field) and `s-unmapped-queue` (the Queue). Build to it, words
  included: a `Review` column with a dashed head, a "Not mapped" chip and "not in board.yaml, counts as backlog"; a
  Queue card "Status not mapped" with the `board.yaml` snippet, "Copy the snippet" and "Dismiss the card". A menu's
  Done never writes `Review`; a person can still pick `Review` by name. Read the note's words in `NOTES`.
- Then the app: the Queue card for the new kind, built from the existing source-check card parts and tokens; the
  column's mark for a status whose declaration is `unmapped` (the app reads it from the status list it already
  fetches; if the field is not in the app's types, `ts-0291-ej` regenerates them).
- No new colour or font: the restyle tokens already in the app.

## Success criteria

- The Queue shows a card per unmapped status with the status name and the fix; dismissing it removes it.
- The board's by-status view shows the column under the option's own name with the mark; the by-category view
  counts its cards under Backlog, with each card showing its own status name.
- Keyboard and screen-reader behaviour match the source-check card's.
- Playwright cases for the card and the column on the app's fake daemon.

## Tests

Write these first, in the app's Playwright specs and unit tests (the fake daemon's statuses gain an `unmapped`
one). See each fail on today's app.

## Notes

- Area: `app/src` (Queue, board columns, call types), `docs/mockups/board.html` (note 108, read only), the app's fake
  daemon fixtures.
- Mock note: 108, approved as drawn (owner, 2026-12-08).
