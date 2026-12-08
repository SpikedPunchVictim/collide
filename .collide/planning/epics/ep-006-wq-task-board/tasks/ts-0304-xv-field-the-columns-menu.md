---
id: ts-0304-xv
kind: task
status: ready
title: "Field: the Columns menu"
owners: []
links:
  - { type: blocked-by, to: ts-0303-hd }
---

## Goal

Note 102 (mock round 16), second half: the Columns menu, the choice it holds, what Save as a view keeps, and the words
on the view row. The modes are drawn by `ts-0303-hd`; this item lets a person choose one.

The note, in its words: "The view row gains a "Columns" menu button, beside the filters. It lists "Auto" as what it
resolves to (Auto: Status, or Auto: Stage of work when the view has more than one source), then Status, Stage of work,
Epic, Label and Source. A mode shows in the list only if it would give two columns or more; the menu says which ones it
hid. Save as a view keeps the choice in layout.groupBy and says so in its dialog; opening a view puts the columns back
to that view's own choice, or Auto. This menu takes the place of the old By status / By stage of work switch. [...] The
view row says "N shown twice", and the column counts then add up to more than the task count."

The app has no By status / By stage of work switch to remove: the mock had one, the app never drew it. Today the mode
comes from the agent's `set_view` (held in the UI store, `FieldView.groupBy` in `app/src/ui/state.ts`) or from the
selected view's `layout.groupBy` (`useField`), else by source count. The person has no way to choose.

## Success criteria

- The view row of the Field (`Board` in `app/src/field/FieldPage.tsx`, beside the filter bar's controls and the layout
  switch) has a "Columns: <word>" menu button, drawn for the board layout only (the mock's `state.layout === 'board'`).
  The button reads "Columns: Auto: Status" or "Columns: Auto: Stage of work" while Auto holds, else "Columns: <mode
  word>". The words are: Status ("the source's own states"), Stage of work ("Backlog to Done"), Epic ("one column for
  each epic"), Label ("one column for each label"), Source ("one column for each place tasks come from"). Put them in
  one place (the mock's `GROUP_WORDS`).
- The menu is a Popover menu like `app/src/field/ViewPicker.tsx` (`role="menu"`, `aria-label="Columns"`, radio items
  with `aria-checked`, the current one checked, keyboard reachable, Escape closes). Its first row is "Auto: <word>" with
  the sub line "More than one source here, so stage of work" or "One source here, so its own states". The rows after it
  are the modes that `ts-0303-hd`'s `offeredModes` gives, in the note's order. A footer says "Save as a view keeps this
  choice." and, when a mode is hidden, "Not offered here, since it would be one column: <the hidden ones, lower case>."
- Picking a row sets the choice for the Field. The choice is one of the five modes or Auto. Auto is a choice made on
  purpose, so it needs its own value: today `null` means "nothing set" and the view's layout then decides. Add `'auto'`
  to the UI state's `groupBy` (or an equivalent), so that a person can leave a saved view's `epic` for Auto. Add a user
  action to `app/src/ui/actions.ts` and the reducer (`app/src/ui/reducer.ts`) so the pick is one Undo step, as the
  agent's `set_view` is (the snapshot Undo). The agent's `group_by` enum stays the five modes (no `auto`); the builder
  lists this under the item's decisions.
- Opening a view puts the columns back to that view's own `layout.groupBy`, or Auto when it has none. The Field state is
  scoped per board and view (`fieldScopeOf`); the builder checks whether returning to a view keeps an earlier pick, and
  clears it on open if so. Opening a view from the ask chip (`app/src/ask/chip.ts`, which writes `layout.groupBy`) draws
  as that view says.
- Save as a view (`SaveView` in `app/src/filters/FilterBar.tsx`, `saveOf` and `saveFromOf` in
  `app/src/filters/model.ts`, and the ask chip's dialog in `app/src/ask/AskChip.tsx`) writes the choice to
  `layout.groupBy` when the choice is not Auto, and says so in the dialog: "The columns are kept with it:
  `layout.groupBy: <mode>`." When the choice is Auto, the line is absent and `layout.groupBy` is not written (a view
  saved from another view copies that view's layout today, and keeps doing so unless the person picked something else).
  The builder checks that `SaveView` stays disabled unless filtering; the note does not change that, so a pick alone
  does not enable it (see the decision below).
- The view row's count line (today `${count} task${...}` in `FieldPage.tsx` and "showing X of Y" in the filter bar)
  gains " · N shown twice" when `ts-0303-hd`'s extra-copy count is above 0, and only then. The count is the number of
  tasks, not of cards. `ts-0305-xn` later formats the numbers; write this item with the existing helper and let that
  item move it.
- Switching modes keeps the selection, the open drawer, the filters and the layout. The agent's `describe` and
  `set_view` replies name the Columns menu where they name how columns are set.

## Tests

Write first, and see them fail:

- `app/test/ui-reducer.test.ts`: the new action sets one of the five or `'auto'`; it is one Undo step; opening a view
  clears it; an agent's `set_view` still wins over an earlier pick and is undone as before.
- `app/test/field-page.test.tsx` and `app/test/filters-page.test.tsx` (or a new `field-columns-menu.test.tsx`): the menu
  lists Auto and only the offered modes, says which it hid, checks the current row, draws "Auto: Status" for one source
  and "Auto: Stage of work" for more, and the view row says "N shown twice" only in label mode with a two-label task.
- `app/test/filters-model.test.ts`: `saveOf` writes `layout.groupBy` for a picked mode and omits it for Auto; the
  dialog's line shows only when a mode is picked.
- `app/browser/fake-columns.spec.ts` (shared with `ts-0303-hd`; add): pick Epic, Label and Source from the menu and see
  the columns; pick Auto after a saved view with `epic`; save a view with Label and see the line in the dialog and the
  view reopen with Label columns; open another view and see its own choice; Undo returns the earlier columns.
- `app/browser/views.spec.ts` or `bridge.spec.ts`: one real-daemon check that a view saved with `layout.groupBy: label`
  is accepted by the daemon and listed back (core checks only that the value is not blank).

## Notes

- Plan text this item changes (the coordinator writes it). In 0.11, where the view row and Save as a view are
  described, add: "The view row has a Columns menu (note 102): Auto, Status, Stage of work, Epic, Label, Source. A mode
  is listed only if it would give two columns or more. Save as a view keeps the choice in `layout.groupBy`; Auto writes
  nothing. Opening a view puts the columns back to the view's own choice, or Auto." Stage 6a's Field bullet and Stage
  6d, if it lists the view row, get the same menu.
- Plan sections: 0.11 (Interface direction, the view row), 0.10 (the view schema). Notes: 102. Area:
  `app/src/field/FieldPage.tsx`, `app/src/field/useField.ts`, `app/src/ui/` (`state.ts`, `actions.ts`, `reducer.ts`),
  `app/src/filters/`, `app/src/ask/AskChip.tsx`.
- Open choices, with the item's pick:
  - Whether a pick alone enables Save as a view. The mock keeps it as it is. The pick is the point of saving for a
    person who only wants other columns, so the coordinator decides; the builder keeps the rule as it is.
  - Whether the agent can set Auto. Pick: no.
  - What the button says when a saved view's mode is not offered here and the Field falls back to Auto: the button says
    "Auto: <word>", since that is what is drawn.
