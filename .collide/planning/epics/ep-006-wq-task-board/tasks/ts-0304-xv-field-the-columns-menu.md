---
id: ts-0304-xv
kind: task
status: done
title: "Tasks: the Columns menu"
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
selected view's `layout.groupBy` (`useTasks`), else by source count. The person has no way to choose.

## Success criteria

- The view row of the Tasks page (`Board` in `app/src/tasks/TasksPage.tsx`, beside the filter bar's controls and the
  layout switch) has a "Columns: <word>" menu button, drawn for the board layout only (the mock's `state.layout ===
  'board'`). The button reads "Columns: Auto: Status" or "Columns: Auto: Stage of work" while Auto holds, else "Columns:
  <mode word>". The words are: Status ("the source's own states"), Stage of work ("Backlog to Done"), Epic ("one column
  for each epic"), Label ("one column for each label"), Source ("one column for each place tasks come from"). Put them
  in one place (the mock's `GROUP_WORDS`).
- The menu is a Popover menu like `app/src/tasks/ViewPicker.tsx` (`role="menu"`, `aria-label="Columns"`, radio items
  with `aria-checked`, the current one checked, keyboard reachable, Escape closes). Its first row is "Auto: <word>" with
  the sub line "More than one source here, so stage of work" or "One source here, so its own states". The rows after it
  are the modes that `ts-0303-hd`'s `offeredModes` gives, in the note's order. A footer says "Save as a view keeps this
  choice." and, when a mode is hidden, "Not offered here, since it would be one column: <the hidden ones, lower case>."
- Picking a row sets the choice for the Tasks page. The choice is one of the five modes or Auto. Auto is a choice made
  on purpose, so it needs its own value: today `null` means "nothing set" and the view's layout then decides. Add
  `'auto'` to the UI state's `groupBy` (or an equivalent), so that a person can leave a saved view's `epic` for Auto.
  Add a user action to `app/src/ui/actions.ts` and the reducer (`app/src/ui/reducer.ts`) so the pick is one Undo step,
  as the agent's `set_view` is (the snapshot Undo). The agent's `group_by` enum stays the five modes (no `auto`); the
  builder lists this under the item's decisions.
- Opening a view puts the columns back to that view's own `layout.groupBy`, or Auto when it has none. The Tasks page
  state is scoped per board and view (`fieldScopeOf`); the builder checks whether returning to a view keeps an earlier
  pick, and clears it on open if so. Opening a view from the ask chip (`app/src/ask/chip.ts`, which writes
  `layout.groupBy`) draws as that view says.
- Save as a view (`SaveView` in `app/src/filters/FilterBar.tsx`, `saveOf` and `saveFromOf` in
  `app/src/filters/model.ts`, and the ask chip's dialog in `app/src/ask/AskChip.tsx`) writes the choice to
  `layout.groupBy` when the choice is not Auto, and says so in the dialog: "The columns are kept with it:
  `layout.groupBy: <mode>`." When the choice is Auto, the line is absent and `layout.groupBy` is not written (a view
  saved from another view copies that view's layout today, and keeps doing so unless the person picked something else).
  The builder checks that `SaveView` stays disabled unless filtering; the note does not change that, so a pick alone
  does not enable it (see the decision below).
- The view row's count line (today `${count} task${...}` in `TasksPage.tsx` and "showing X of Y" in the filter bar)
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
  nothing. Opening a view puts the columns back to the view's own choice, or Auto." Stage 6a's Tasks bullet and Stage
  6d, if it lists the view row, get the same menu.
- Plan sections: 0.11 (Interface direction, the view row), 0.10 (the view schema). Notes: 102. Area:
  `app/src/tasks/TasksPage.tsx`, `app/src/tasks/useTasks.ts`, `app/src/ui/` (`state.ts`, `actions.ts`, `reducer.ts`),
  `app/src/filters/`, `app/src/ask/AskChip.tsx`.
- Open choices, with the item's pick:
  - Whether a pick alone enables Save as a view. The mock keeps it as it is. The pick is the point of saving for a
    person who only wants other columns, so the coordinator decides; the builder keeps the rule as it is.
  - Whether the agent can set Auto. Pick: no.
  - What the button says when a saved view's mode is not offered here and the Tasks page falls back to Auto: the button
    says "Auto: <word>", since that is what is drawn.

### Built

- `app/src/tasks/model.ts`: `GROUP_WORDS` (the one place the five words and their sub lines are written), `autoMode`
  (what Auto draws; `groupMode` now calls it) and `chosenColumns` (the mode when the view's tasks can fill it, else
  `'auto'`).
- `app/src/tasks/ColumnsMenu.tsx` (new): `ColumnsMenu` (a Popover button, "Columns: Auto: <word>" or "Columns: <word>")
  and `ColumnsMenuBody` (`role="menu"`, `aria-label="Columns"`, `menuitemradio` rows with `aria-checked`, Auto first
  with its sub line, then `offeredModes`, then the footer and the "Not offered here" line). Escape closes it and gives
  the focus back to the button; the first row takes the focus on open.
- `app/src/tasks/TasksPage.tsx`: the menu is drawn on the view row for the board layout only (not for the run order,
  the graph or a lens); the count reads "7 tasks · 2 shown twice" only when `lanesOf`'s `extra` is above 0; the pick
  and the Save as a view choice are passed down.
- `app/src/tasks/useTasks.ts`: `setGroupBy` (a scoped `user/columns_set`), and `select` now dispatches
  `user/field_scoped` for the opened view, so opening a view puts the columns back to the view's own, or Auto.
- `app/src/ui/state.ts`, `actions.ts`, `reducer.ts`: `ColumnsChoice` (`GroupBy | 'auto'`), `FieldView.groupBy` takes
  it, and `user/columns_set` goes through `setScreen`, so it is a person's edit: one Undo step like `set_view`, a no-op
  pick keeps the Undo. The agent's `group_by` enum is still the five modes.
- `app/src/filters/model.ts`: `saveOf(base, filters, name, columns?)` writes `layout.groupBy` for a mode, drops it
  from the copied layout for Auto, and leaves the copy alone with no pick; `keptColumnsOf` says what will be written.
  `app/src/filters/FilterBar.tsx`: `SaveViewBody` says "The columns are kept with it: `layout.groupBy: <mode>`." only
  then; `SaveView` stays disabled unless filtering.
- `app/src/ask/chip.ts`, `AskChip.tsx`: `savedViewOf` treats `'auto'` as "nothing" and drops the grouping; the ask
  chip's Save as a view says the same line (`keptColumnsOfChip`); the chip's `layout.groupBy` line skips Auto.
- `app/src/ui/tools.ts` (and the regenerated `app/src-tauri/ui-tools-manifest.json`), `app/src/ui/call.ts`: the
  `set_view` description and `group_by` description name the Columns menu; a `set_view` reply that grouped the columns
  says "The columns are also in the Columns menu." before "The person can undo it."
- Tests, red at runtime before the code was written (vitest): `app/test/ui-reducer.test.ts` (the pick sets a mode or
  Auto, leaves filter and sort, keeps the Undo on a no-op, an agent's `set_view` after a pick undoes back to the pick,
  forgotten on `user/field_scoped`, the two list-driven cases for `user/columns_set`);
  `app/test/field-columns-menu.test.tsx` (new, whole file red: the module was missing);
  `app/test/filters-model.test.ts` ("Save as a view keeps the columns", 5 red; the no-pick and Auto-over-whole-board
  cases pass either way as guards); `app/test/filters-page.test.tsx` (the dialog line, red; the absent-line case is a
  guard); `app/test/ask-chip.test.ts` (the chip's save). The agent-cannot-set-Auto test passes either way (a guard).
- Browser: `app/browser/fake-columns.spec.ts` (six added tests: the menu and Escape, the keyboard, a view of one source,
  switching keeps selection and drawer and filter, opening a view resets the columns, Save as a view with the line and
  with Auto) and `app/browser/views.spec.ts` (one real-daemon test: a view saved with `layout.groupBy: label` is
  accepted, listed back, and opens with "Columns: Label"). These were written before the code but were first run after
  it, so they were not seen red.

### Decisions for the owner

- A pick is one Undo step, but the chip's Undo is a snapshot of the screen: a pick made after an agent's `set_view`
  ends that chip's Undo (the same rule as a filter edit). Alternative: keep the Undo and undo both. Recommend as built.
- Opening a view now also puts the filter bar's choices back, since `select` starts a new scope (before, returning to a
  view brought its earlier chips back). Alternative: clear only the columns, which needs a second action. Recommend as
  built: it is what the code comment on the filters already says ("forgotten with the view").
- The agent cannot set Auto: `group_by` stays the five modes, and Auto lives only in the UI state. Recommend as built.
- A saved mode that is not offered shows "Auto: <word>" on the button and checks the Auto row. Recommend as built.
- A pick alone does not enable Save as a view; it stays disabled unless the Tasks page is filtering. Alternative: enable
  it when the pick differs from the view's own, since that is the whole reason a person saves. Recommend that change, as
  a separate small item; it is the coordinator's call.
- The words come from one table (`GROUP_WORDS`); the "Not offered here" list is in the order of the modes, lower case.
- Over a view with its own `layout.groupBy`, Save as a view with no pick keeps that grouping (the copy is unchanged),
  and the dialog says so. Recommend as built.
- Proposed plan text is the one in this item's Notes, unchanged.

- Reviewer (2026-12-09): took Decisions as recommended, except that enabling Save as a view for a pick alone goes
  to the owner (the mock enables it only while filtering, and the app matches). Opening a view clears the filter bar
  too: the pick and the filters share one per-view scope (`scoped` in `ui/reducer.ts`), which already reset on a
  filter edit in another view. Re-ran the reducer, filters, ask-chip and columns tests (237) and the Playwright spec
  (12). With the pick ignored by the reducer, 4 were red; with the open-a-view reset removed, the spec's reset case
  was red; restored both.

### Not done, by design

- No change to core or the daemon: `layout.groupBy` was already a non-blank string, and the real-daemon test checks it.
- "Save as a view" is not enabled by a pick alone (see the decision above).
- The count of shown-twice cards is not formatted: `ts-0305-xn` does that.
- Auto is not offered to the agent, and the Describe box still sets only filters.
