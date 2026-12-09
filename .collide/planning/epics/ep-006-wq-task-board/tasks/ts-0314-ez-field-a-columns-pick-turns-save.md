---
id: ts-0314-ez
kind: task
status: ready
title: "Field: a Columns pick turns Save as a view on"
owners: []
links:
  - { type: blocked-by, to: ts-0305-xn }
---
## Goal

A Columns pick alone can be saved as a view. Today "Save as a view" is enabled only while the filter bar holds a
filter (`isFiltering` in `SaveView`, `app/src/filters/FilterBar.tsx`), and `saveOf` in `app/src/filters/model.ts`
refuses with "Choose something to filter by first." So a person who picks "Epic" in the Columns menu (`ts-0304-xv`)
cannot save that choice, though the menu's footer says "Save as a view keeps this choice."

Decided (owner, 2026-12-09): a pick that differs from the view's own turns Save on. The approved mock (note 102)
enables Save only while filtering; this item goes past the mock by the owner's decision. Do not edit the mock.

## Success criteria

- "Save as a view" is enabled when the filter bar holds a filter, or when the Columns pick differs from what the open
  view's own `layout.groupBy` resolves to (a mode against the view's own mode or Auto; Auto against a view that names
  a mode). One function says this, beside `keptColumnsOf`, and the button and `saveOf` both use it.
- Saved with no filter, the new view keeps what the base view picks: `over` a built-in view, or the base view's
  `where` (as `saveOf` copies it today), or `where: true` when there is no base view. `saveOf` no longer refuses for
  want of a filter when the pick differs; it still refuses an empty name, and with neither a filter nor a different
  pick it refuses as today.
- The dialog shows the `layout.groupBy` line as `ts-0304-xv` made it, and the `where`/`over` lines as `saveFromOf`
  gives them.
- Unit tests of the enable rule (filter only, pick only, both, neither, Auto against a named mode) and of `saveOf` with
  a pick and no filter (no base, a built-in base, a user view base). A Playwright case on the fake daemon: pick
  "Label" with no filter, save, reopen the saved view, and the columns are Label.

## Tests

As above.

## Notes

- Built before it: `ts-0303-hd` (87e2474), `ts-0304-xv` (6ec8a23). Read their Built, Decisions and Reviewer sections.
- `saveOf` with no base view uses `celOf(filters)!`, which is null with no filter: that path needs `where: true`.
