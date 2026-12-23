---
id: ts-0300-rw
kind: task
status: done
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
- The mock: note 108, scenarios `s-unmapped` (the Tasks page) and `s-unmapped-queue` (the Queue). Build to it, words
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

### Built

- `app/src/loop/StatusCheckCard.tsx` (new): the card of a `status_check` item, mirroring the source-check card:
  role `group` named "A project status the board does not map", the "Status not mapped" chip, the pack and age, the
  item's own title and detail, where the tasks go (count, or none when unknown), the `board.yaml` snippet in a `pre`
  with "Copy the snippet", what a category op does, and "Dismiss the card" with its note as the button's description.
  `mappingSnippet` quotes a status that is more than words, so the YAML reads it back whole.
- `Queue.tsx` draws a card per source-check or status-check item and counts both for the empty state.
  `source-facts.ts` reads the pack and the count of the source's tasks that have the status, from the status in the
  item (so a colon in a status needs no id parsing). `loop.ts` and `words.ts` give Dismiss its notice.
  `CopyButton` has an optional `words` prop.
- `field/model.ts`: `Column.unmapped`, with the sub line "not in board.yaml, counts as backlog". `TasksPage.tsx`
  draws that column with a dashed head and a "Not mapped" chip (an outline Badge, with a title saying what it means).
  The shut column is not marked. By category nothing changed: the cards already carry their status chip.
- Tests: the fake daemon gains `statusCheckItem`, `listedStatus` and the `unmapped-status` world. New cases in
  `field-model`, `field-page`, `loop-view` and `loop-page` tests, and 7 Playwright cases in
  `app/browser/fake-status-check.spec.ts` (words, Copy, Dismiss, keyboard, accessible group and description, both
  views). Red first at runtime: 8 vitest cases failed (column unmarked, no chip, no dashed head, no facts, the
  generic dismiss notice); the card cases failed to import. The by-category case passes on today's app by nature,
  and the Playwright cases were written against the same missing code but not run before it.
- Gates: typecheck, `pnpm check`, `pnpm test` (vitest 2392 in app, Playwright 388, packs 1248 and 341), the app
  build, `build:packs --out`, cargo build, clippy and fmt all pass. No Rust or wire type changed.

### Decisions for the owner

1. The snippet puts the status under `review` as a place to start, since the card cannot know the category the
   person wants. The text says to pick the category.
2. The count is of the source's tasks with that status on the board's listing; with an unreadable listing the card
   says only that the tasks count as backlog.
3. Dismiss has its own notice: "Dismissed. It shows again after a restart, while the option stays unmapped."
4. The shut (folded) column shows no mark; only the open head does.

- Reviewer (2026-12-08): took the Decisions as recommended; the snippet under `review` is the mock's own. Read the
  card against note 108's drawing: same chip, title, snippet, words and buttons. Re-ran the four app test files (457)
  and the new Playwright spec alone (7). With the column's `unmapped` flag left out of the model, four were red;
  restored.

### Not done, by design

- No Retry: the fix is in `board.yaml`.
- No write of `board.yaml` by the app: the person copies the snippet.
- The mock, IMPLEMENTATION_PLAN.md and the plan text are untouched.
