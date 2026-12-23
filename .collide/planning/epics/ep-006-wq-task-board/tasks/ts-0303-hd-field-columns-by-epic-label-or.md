---
id: ts-0303-hd
kind: task
status: done
title: "Tasks: columns by epic, label or source"
owners: []
links: []
---

## Goal

Note 102 (mock round 16), first half: the Tasks page draws columns by epic, by label and by source, and the checks let
the agent and a saved view ask for them. This is open question 11 in `IMPLEMENTATION_PLAN.md` ("Tasks lanes by epic,
label or source"; owner, 2026-11-29: an item after Stage 6d), and the three modes `ts-0202-ab` refused as "not drawn on
the Tasks page yet". The Columns menu that lets a person pick a mode is `ts-0304-xv`. This item has no menu.

Today the Tasks page has two modes. `GroupMode` in `app/src/tasks/model.ts` is `'status' | 'category'`. `groupMode`
picks one from the view's `layout.groupBy`, or else by source count (one source is `status`, more is `category`).
`columnsOf` makes the columns and `lanesOf` puts each card in the one column of its status or category. In
`app/src/ui/state.ts`, `GROUP_BYS` names five values and `BUILT_GROUP_BYS` the two that are drawn. `groupByOf` in
`app/src/ui/validate.ts` refuses the other three. `core/src/view.rs` checks only that `layout.groupBy` is not blank, so
core needs no change.

The note, in its words, for the three modes:

- **Epic**: one column for each epic that has tasks in the view, in the plan's epic order, then "No epic". Its sub line
  reads "17 of 20 done".
- **Label**: one column for each label, sorted, then "No label". A task with two labels shows in each label's column.
  Its home is its first label, where it carries "Also: <the others>". The other copy is dashed and carries
  "Also under <home>". Opening any copy opens the one task, and every copy shows as selected.
- **Source**: one column for each source, named as the board names it. A view with one source does not offer it, since
  one column says nothing.
- Columns are built from the tasks of the view, so an epic, label or source with none is not drawn (status columns
  still are). The filter bar can empty a column; it then says "Nothing here". Each card still shows its own status,
  coloured by its stage, as stage columns do.
- A mode shows in the menu only if it would give two columns or more (`ts-0304-xv` draws the menu; this item gives it
  the answer).

## Success criteria

- `GroupMode` has five values: `status`, `category`, `epic`, `label`, `source`. `columnsOf` and `lanesOf` build the
  columns of the three new modes from the tasks of the view (`data.tasks`), before the filter bar cuts them, as the
  mock's `builtColumns` and `columnKeys` do. Check how `useTasks` and `load.ts` hand the view's tasks and the filtered
  tasks to the model; the columns must come from the view's.
- Column order: epic columns in the plan's epic order (`epicsOf` and `rankOf` in `app/src/epics/model.ts`), then
  "No epic". Label columns sorted, then "No label". Source columns in the order the board declares its sources
  (`data.sources`), named as the board names them (the source's `name`). Nothing is invented for "sorted": use one
  comparison for all labels and say which in a comment.
- Sub lines: an epic column reads "N of M done" (done is the category `done` or `dropped`, as the mock's `isOpen`
  says; the builder checks `isOpen` in `app/src/tasks/model.ts`), counted over the tasks of the view. "No epic" reads
  "in no epic". "No label" reads "carry no label". A label column or a source column reads "N open".
- `Column.category` becomes optional (or a `none` value) for the three modes, since an epic, a label or a source is not
  a stage. Such a column has a neutral dot, and `isShut` in `app/src/tasks/folds.ts` does not fold it by default.
  Fold keys are `column.key`; an epic id, a label and a source name cannot clash inside one mode, and folds are kept
  per board and view, so the builder checks that a mode change does not read another mode's fold (key by mode if it
  does).
- A two-label task gets one card in each label's column. `Card.id` stays the task's, so that selecting the task selects
  every copy (`selectedIds` and `aria-current` in `app/src/tasks/CardButton.tsx`). The React key, and anything that
  needs one element for one card (`data-card`, `app/src/tasks/walk.ts`, `navigation.ts`), uses the column too. Opening
  any copy opens the one task in the drawer. Arrow-key walking visits each copy once.
- The home copy (first label) carries a chip "Also: <the others>", and each other copy carries "Also under <home>" and
  is drawn dashed (add the chip ids to `Chip` in `app/src/tasks/model.ts` and their words and look in the component
  that draws chips; the dashed look is a class on the card, from the mock's `.card` copy style). A task with one label
  has neither chip.
- In the three new modes, each card shows its own status chip coloured by its stage (the chip that status columns
  omit; `cardOf` already takes `mode`).
- A column with no card after the filter bar says "Nothing here" (the Tasks page's empty column text today).
- `lanesOf` also returns the number of extra copies (tasks counted again): the sum over the view's tasks of
  `labels.length - 1` when the mode is `label`, else 0. `ts-0304-xv` prints it as "N shown twice". Column counts add up
  to more than the task count in that mode, which is as drawn.
- `groupByOf` in `app/src/ui/validate.ts` accepts `epic`, `label` and `source`: `BUILT_GROUP_BYS` becomes the five
  values (equal to `GROUP_BYS`; the builder may delete one of the two names if nothing else needs both). The tool enum
  in `app/src/ui/tools.ts` follows, the manifest `app/src-tauri/ui-tools-manifest.json` is regenerated with
  `pnpm gen:ui-tools`, and the stale-manifest check and the Rust manifest test pass.
- A mode the view cannot offer (for example `epic` on a view whose tasks are in one epic, or `source` with one source)
  is not an error for `set_view`: the Tasks page draws Auto, as the mock's `groupMode` does. This item adds the function
  `offeredModes(data)` (name free) that says which modes give two columns or more, and `groupMode` uses it for the
  fallback. Status and Stage of work are always offered.
- A saved view whose `layout.groupBy` is `epic`, `label` or `source` draws those columns (the Tasks page reads the
  view's layout today in `useTasks`; the builder confirms and adds the case if a check blocks it).
- `changedCards` in `app/src/tasks/live.ts` and the Live stamp still work: a copy counts as changed when the card in
  its column changed. The agent's `set_view` reply and `describe` text name the new modes where they name the old two.

## Tests

Write first, and see them fail:

- `app/test/field-model.test.ts`: epic columns come in the plan's order, then "No epic"; labels sorted, then "No label";
  sources in declared order, by name; the sub lines above; an epic, label or source with no task in the view is not
  drawn, and a status column with none still is; a two-label task is in both label columns, with "Also: b" at its home
  and "Also under a" on the copy; a one-label task has neither; the extra-copy count; the offered modes for a view with
  one epic, one source, no labels and for a mixed one; a mode not offered falls back to Auto.
- `app/test/ui-tools-agent.test.ts`: `set_view` with `group_by` of `epic`, `label`, `source` is accepted (the test that
  expects 'group_by "epic" is not drawn on the Tasks page yet; supported: status, category' changes to a refusal of an
  unknown value, such as "stage"). `app/test/ui-tools-manifest.test.ts` holds the five-value enum.
- `app/test/field-page.test.tsx` (or a new `field-columns.test.tsx`): the page draws the columns and the dashed copy,
  and both copies read as selected when one is opened.
- `app/test/field-live.test.ts`: a changed task is flagged in each column that holds it.
- `app/browser/fake-columns.spec.ts` (new, fake owner): a world with two epics, two-label tasks and two sources
  (extend `app/test/support/field-world.ts` or a new world in `worlds.ts`; the builder looks for one that has them).
  The agent's `set_view` with each mode draws the columns by name; one click on a copy opens the drawer and both copies
  show as selected; a filter that empties a column shows "Nothing here". Scenarios `s-cols-epic`, `s-cols-label` and
  `s-cols-source` of the mock are the pictures to match.
- A real-daemon spec is not needed: nothing here reaches the daemon, since `layout.groupBy` is only stored.

## Notes

- Plan text this item changes (the coordinator writes it). In 0.10, "Status categories", the bullet "Board columns
  (`layout.groupBy`) are `status` or `category`" becomes: "Board columns (`layout.groupBy`) are `status`, `category`,
  `epic`, `label` or `source` (note 102). Auto, with no `groupBy`, is `status` for a view of one source and `category`
  for more. An epic, label or source column is built from the tasks of the view, so one with none is not drawn. A view
  that names a mode which would give fewer than two columns is drawn as Auto. A task with two labels shows in each
  label's column; its home is its first label." Stage 6a's Tasks bullet ("by status or by category") gets the same
  five. Open question 11 closes with this item's id. The view schema's example `groupBy: category` stays.
- Plan sections: 0.10 (Status categories, the view schema), 0.11 (Interface direction, `group_by`), Stage 6a, Stage 6d,
  open question 11. Notes: 102.
- Area: `app/src/tasks/` (`model.ts`, `TasksPage.tsx`, `CardButton.tsx`, `folds.ts`, `walk.ts`, `live.ts`,
  `useTasks.ts`), `app/src/ui/` (`state.ts`, `validate.ts`, `tools.ts`), `app/src-tauri/ui-tools-manifest.json`.
- Open choices the note leaves, with the item's pick (the coordinator may change them):
  - Epic order when the plan has none for an epic: by rank, then id, as the epic strip does.
  - "Done" in "17 of 20 done" counts `done` and `dropped`. The note does not say how a dropped task counts.
  - Counts are over the tasks of the view, not the whole board. The note says columns are built from the view.
  - A view that names a mode it cannot offer is drawn as Auto without a message. The note is silent.
- The note says "named as the board names it" for sources; `SourceDecl.name` is that name.

### Built

- `app/src/tasks/model.ts`: `GroupMode` and `GROUP_MODES` hold the five modes. `groupMode(data, groupBy)` uses epic,
  label or source only when `builtColumnsOf` gives two or more columns, else Auto. `offeredModes(data)` filters
  `GROUP_MODES` the same way. `builtColumnsOf`, `epicOf`, `labelsOf` and `keysOf` build the columns. `lanesOf` places
  the cards, makes the label copies and counts `extra`. `Column.category` is now optional. `Card` gains `copy` and
  `slot`. New chips `also` and `also-under`.
- `app/src/tasks/CardButton.tsx`: `data-copy`, a dashed border for a copy, and the two chips.
- `app/src/tasks/colours.ts`: `columnDot` (neutral dot when a column has no category) and the chip tones.
- `app/src/tasks/TasksPage.tsx`: React key is `card.slot`; `closeDrawer` focuses the first match only.
- `app/src/tasks/live.ts`: `changedCards` keys per `card.slot` and flags by `card.id`, so each copy is flagged.
- `app/src/ui/state.ts`, `validate.ts`, `tools.ts`: `BUILT_GROUP_BYS` removed; `groupByOf` and the `set_view` enum use
  the five values of `GROUP_BYS`. `app/src-tauri/ui-tools-manifest.json` regenerated with `pnpm gen:ui-tools`.
- Tests, seen red at runtime with `groupMode` stubbed or `live.ts` keyed by id, then green:
  - `app/test/field-model.test.ts`: the groupMode tests, `columns by epic, label or source` (21 of 108 failed) and
    `the modes a view can offer`.
  - `app/test/field-columns.test.tsx` (new, 10 page tests; 8 failed red).
  - `app/test/field-live.test.ts`: 3 new tests (1 red with the stub, 3 red when keyed by id).
  - `app/test/ui-tools-agent.test.ts` (3 red) and `app/test/ui-tools-manifest.test.ts` (1 red).
  - `app/browser/fake-columns.spec.ts` (new, 6 tests; 5 red). The one-epic Auto test is a guard that passes either way.
  - Guards that pass either way: no status chip in status mode, no copies outside label mode, a status column with no
    task, fallback to Auto.
  - Support: `columnsWorld()` in `app/test/support/field-world.ts`; `withAsk(world, confinement)` in
    `app/test/support/ask-world.ts`; the `field-columns` world in `app/test/support/worlds.ts`.
- Gates: `pnpm typecheck`, `pnpm check`, `pnpm build:packs` and `pnpm test` (vitest and 402 Playwright) all pass.

### Decisions for the owner

- Column keys are prefixed (`epic:<id>`, `label:<name>`, `source:<name>`; `epic:` and `label:` for the none column), so
  a fold never clashes across modes. Alternative: bare names. Recommend prefixed.
- Epic column label is the epic title; order is `epicsOf` (rank, then id). A task's epic is its first collection that
  the strip lists. Alternative: epic id as label. Recommend title.
- Columns and offered modes come from `inView` (before the filter bar), so a filter empties a column and shows
  "Nothing here" without dropping it. Auto still reads `data.tasks`. Recommend as built.
- `data-card` stays the card id, so selection works for both copies; `data-copy` marks the copy and `slot` is the
  React key. Alternative: a unique `data-card` per copy. Recommend as built.
- A dropped task counts as done in "N of M done". Alternative: not done. Recommend as built.
- A column with no category gets a neutral dot (`bg-muted-foreground`), as no new colour may be added.
- A mode that cannot be offered falls back to Auto with no message. Alternative: a note under the toolbar. Recommend
  silent, as the item chose.
- `field/model.ts` imports `epicsOf` from `epics/model.ts`, a circular import used only at call time. Alternative:
  move `epicsOf` to a shared module. Recommend leaving it until a third user appears.
- The `extra` count is over the cards shown (after the filter), not the view's tasks as the item said. Alternative:
  count over `inView`. Recommend as built, because ts-0304-xv shows "N shown twice" for what is on screen.
- "No epic" and "No label" columns are drawn only when the view holds such a task.
- Proposed plan sentences: the three in this item's Notes (0.10 Status categories bullet, Stage 6a Tasks bullet, open
  question 11 closes with ts-0303-hd), unchanged.

- Reviewer (2026-12-09): took the Decisions as recommended. Checked the two against the mock: columns come from the
  view's tasks before the filter bar (`builtColumns`), and "shown twice" counts the same filtered list as the view
  row's task count (`viewbarHtml(tasks)` passes it to `copiesNote`), so the build is right and this item's "the
  view's tasks" was not. Re-ran the Tasks page and UI-tools tests (250) and the new Playwright spec (6). With one card
  per task (copies cut), 7 were red; restored. The plan sentences wait for `ts-0304-xv`.

### Not done, by design

- The Columns menu and the "N shown twice" text: ts-0304-xv.
- Core needs no change; nothing here reaches the daemon.
