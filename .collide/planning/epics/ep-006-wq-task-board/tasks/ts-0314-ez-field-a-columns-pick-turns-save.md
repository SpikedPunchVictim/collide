---
id: ts-0314-ez
kind: task
status: done
title: "Tasks: a Columns pick turns Save as a view on"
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

### Built

- `app/src/filters/model.ts`: new `canSaveOf(base, filters, columns)`, beside `keptColumnsOf`. True with a filter, or
  with a pick that differs from the open view's own `layout.groupBy` (a mode against the view's mode or Auto, Auto
  against a named mode). The button in `SaveView` (`FilterBar.tsx`) and `saveOf` both call it. `saveOf` still refuses
  an empty name, and with neither a filter nor a different pick it refuses in the old words.
- `saveOf` with a pick and no filter: no base is `where: 'true'` plus the layout; a built-in base is `over` its name;
  a view base copies its rules as before and keeps its own `filter` as it was. No `filter` key is written when there
  is none. `filterOf` now returns null for "none" instead of reading a null `celOf` with `!`.
- `saveFromOf`: `SaveFrom.filter` is `string | null`. The dialog (`SaveViewBody`) drops the "Then your filter" step
  and the "then your filter keeps the ones it matches" clause when it is null. The `where`/`over` and
  `layout.groupBy` lines are as `ts-0304-xv` made them.
- `defaultNameOf`: a pick with no filter starts the name as "<view>, columns" (not "filtered").
- `app/test/support/cel-lite.ts`: the fake world now knows the term `true`, which the new `where` is. Nothing else
  changed there.
- Tests, all seen red at runtime against the old rule (a stub of `canSaveOf` returning `isFiltering`, the old
  `saveOf` and the old button), none deleted or loosened. `app/test/filters-model.test.ts`, the block "a Columns pick
  alone can be saved as a view": the enable rule (filter only, pick only, both, neither, own mode, Auto against a
  named mode, mode against none), `saveOf` with no filter over no base, a built-in, a user view, a view with a filter
  and a bare view, Auto over a grouped view, the refusals, `saveFromOf` with no filter, `defaultNameOf`. 13 of the 14
  failed (the refusals test pins today's behaviour and passed, as it should). `app/test/filters-page.test.tsx`,
  "Save as a view with a Columns pick and no filter": the button is on for a pick, on for Auto over `mine`, off with
  no pick, the view's own mode, or Auto over a view with no mode (2 of 3 seen red with the old button; the dialog
  test passes against the old button because it reads `SaveViewBody`, whose red is the model test).
  `app/browser/fake-columns.spec.ts`, "a Columns pick alone turns Save as a view on...": Save is off, pick Label, Save
  is on, the dialog says `layout.groupBy: label`, the saved view has `where: 'true'`, `layout.groupBy: label` and no
  `filter`; open another view, reopen it, the columns are Label. Seen red with the old button (`toBeEnabled`
  received disabled).

### Decisions for the owner

- A pick equal to the view's own mode does not turn Save on. Alternative: any pick turns it on. Recommend keeping:
  saving the view as it already is changes nothing.
- The view's "own" mode is its `layout.groupBy` for a built-in too (what the board draws), though `keptColumnsOf`
  gives a built-in none to keep. Recommend keeping.
- With no filter the saved view keeps the base view's own `filter`, and writes none when it has none.
- With no filter the name starts as "<view>, columns" (over the whole board still "My view"). Alternative: "<view>,
  filtered" as today, which says something untrue. Recommend keeping.
- With no filter the dialog has no "Then your filter" step, and its first sentence ends at "pick the tasks first."
  Recommend keeping.
- The refusal for a pick equal to the view's own is the old "Choose something to filter by first." It is unreachable
  from the button, which is off then. Recommend keeping.
- Plan text, for the coordinator to put in 0.11 (Interface direction), beside note 102: "Save as a view is on while a
  filter is chosen or the Columns pick differs from the open view's own columns."

### Reviewer

- Coordinator reran (2026-12-09): `filters-model`, `filters-page` and `field-columns-menu` (130 pass);
  `fake-columns` and `fake-filters` in Playwright (32 pass). Red check: with `canSaveOf` false for every pick, 12 of
  the model and page tests fail; restored, all pass.
- A view with `over` and no `filter` passes `check_view` in `core/src/view.rs`, so a pick saved over a built-in view is
  valid in the real daemon, not only in the fake.
- The builder's two load flakes (`pack-sdk` generated test, `packs/plan` lock test) touch no file of this item.

### Not done, by design

- The mock (`docs/mockups/board.html`, note 102) is not edited, as the brief says; it still enables Save only while
  filtering. A later mock round may draw the new rule.
