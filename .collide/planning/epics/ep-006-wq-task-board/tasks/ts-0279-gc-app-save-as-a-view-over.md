---
id: ts-0279-gc
kind: task
status: done
title: "App: Save as a view over any view"
owners: []
links:
  - { type: blocked-by, to: ts-0278-ae }
---

## Goal

Stage 6d (open question 10; mock round 14, note 98): Save as a view works on any view. The dialog says the view's rules
pick the tasks first (its `where`, `include` and `closure`), then the person's filter keeps those it matches, and shows
both. The saved view copies the base view's rules in, so a later change to the view it started from does not change the
saved one. It uses the keys `ts-0278-ae` adds to a view file (`filter`, `over`).

Today `cannotSave` in `app/src/filters/model.ts` refuses a built-in view and any view with `include` or `closure`, and
`saveOf` writes the base's `where` with the choices and-ed in. `SaveView` in `app/src/filters/FilterBar.tsx` shows "Save
is off: ..." for those.

## Success criteria

- `cannotSave` is gone for a built-in view and for a view with `include` or `closure`. Save stays off for "Choose
  something to filter by first", an empty name, and the name rules of `saveBoxOf` (unchanged).
- `saveOf` writes, for a base that is:
  - the whole board: as today (`where` from the choices);
  - a view with rules (`where`, `include`, `exclude`, `closure`, `layout`): the same rules copied into the new view, and
    the choices as `filter`. When the base already has a `filter`, the new `filter` is `(<base's>) && (<choices>)`.
    `name`, `queue` and `description` are not copied; `workflow` and `profile` are copied (open, split D11; the
    recommendation is to copy every key but those three);
  - a built-in view (`ready`, `bottlenecks`): `over: <name>` and `filter` (split D9, as `ts-0278-ae`).
A pack's view (`collide/plan/...`) is copied the same way; the saved file names no pack.
- The dialog (note 98, `saveViewModal` in the mock) opens for any base other than the whole board with the sentence "It
  starts from the plan pack's view / your view / this board's view <name>. Its rules pick the tasks first; then your
  filter keeps the ones it matches", two steps ("Its rules, copied in" and "Then your filter", each the text of the
  file's keys), and the line "The view is kept for you. A later change to <name> does not change it." For a built-in,
  the first step reads `over: ready` and the sentence says the rule is Collide's own.
- A saved view over a view with `closure` or `include` lists only the tasks that `filter` keeps out of them. Changing
  the base view afterwards (its `where`, or a pack's update) does not change the saved view's members. A saved view over
  a built-in follows Collide's rule for it.
- Share with team (`ts-0190-tz`) writes the new keys with the other files. Replace (`ts-0220-oc`) of a view saved this
  way keeps its copied rules.
- The view list shows the saved view as the person's own, with the filter chips cleared after a save, as today.

## Tests

Write first:

- `app/test/filters-model.test.ts`: `saveOf` over each base in the list above; the `filter` of a base that has one; no
  `cannotSave` words are left; the copied keys and the three not copied.
- `app/test/filters-page.test.tsx`: the dialog shows both steps for a rules view, a pack's view and a built-in, the
  plain one for the whole board; Save sends the view through `ViewInput`.
- `app/browser/fake-filters.spec.ts`: save over a built-in view, over a closure view; the saved view lists only what the
  filter keeps; a later change to the base (in the fake world) leaves it as it was.
- `host/tests/` (one test): a view file with `over` or a copied `closure` plus `filter` lists what the criterion says,
  through `task.list`, with the plan provider.

## Notes

- Plan: Stage 6d bullet "A view-level `filter`", criterion 9; note 98 of the mock. Area: `app/src/filters/model.ts`
  (`cannotSave`, `saveOf`, `saveBoxOf`), `FilterBar.tsx` (`SaveView`), the generated `ViewInput` type.
- The mock draws Bottlenecks with `where: 'unblocks >= 3'`. The real `bottlenecks` has no `where` (a rule in
  `core/src/view_builtin.rs`). The dialog here shows `over: bottlenecks`, not that line (split, contradictions).
- Copying the base's rules needs them: `task.views` returns each view's parts (`ViewEntry.view`). A pack's view that the
  board adopts is listed with its `where`.
- The save writes to the person's own views only, and the daemon still refuses a name that a built-in or a pack has.

### Built

- `app/src/filters/model.ts`: `cannotSave` is gone. `saveOf` copies the base view's rules and writes the choices as
  `filter`. Over the whole board it writes `where` from the choices, as before. Over a view it copies `where`,
  `include`, `exclude`, `closure`, `over`, `layout`, `workflow` and `profile`, leaves out `name`, `queue` and
  `description`, and sets `filter` to `(<base's filter>)`, then the choices, one term to a line. A built-in base saves
  as `over: <name>` plus `filter`. A pack's view is copied the same way and the file names no pack. New `saveFromOf`
  gives the dialog its words: `whose`, `rules` and `filter` as the file writes them.
- `app/src/filters/FilterBar.tsx`: the "Save is off" note and the disabled button are gone. New exported
  `SaveViewBody` draws what is under the name: the sentence, the steps "Its rules, copied in" and "Then your filter",
  and the closing line. The whole board keeps its one line. Replace keeps its sentence. The popover is wider
  (`w-96`) for the key blocks.
- `app/src/ask/chip.ts`: the ask chip's own Save keeps its old refusal. The check moved here as a private
  `cannotSave`, so its words and tests are unchanged. Widening the chip is not part of this item.
- Fake world (`app/test/support/field-world.ts`): `membersOf` reads a view's rules (`where`, `include`, `closure`
  through `closureOf`, `over`, `exclude`, then `filter`). A view saved through `task.save_view` is listed from its own
  rules each time, so a built-in's rule is followed and a copied closure is not changed by the base. New
  `editView` rewrites a view the board lists. `filtersWorld` has a new view, `drawer-run` (a closure to epic 002).
  `app/browser/fake/main.tsx` has `collideFake.editView` for the specs.
- Tests: `app/test/filters-model.test.ts` (the `Save as a view` block rewritten; new block for `saveFromOf`),
  `app/test/filters-page.test.tsx` (Save is on over every kind of view; `the Save dialog` block;
  Save through `ViewInput`), `app/browser/fake-filters.spec.ts` (the "Save is off" spec replaced by three: over a
  built-in view, over a closure view, a later change to the base), `app/browser/s6.spec.ts` (the Replace scenario now
  reads the epic in `where` and the chips in `filter`, over the real daemon), and the host test
  `a_view_saved_over_ready_or_with_a_copied_closure_lists_only_what_its_filter_keeps_of_them` in
  `host/tests/daemon_plan_views.rs`.
- Seen red at runtime, with `model.ts` put back to the old one and `saveFromOf` stubbed to null: 15 model tests, 7
  page tests and the three new `fake-filters` specs. Not seen red: the host test (the daemon of `ts-0278-ae` already
  reads the keys, so it passes at once; it pins the criterion) and the page test "Save is on over every kind of view"
  (it fails only against the old `FilterBar`, which I did not restore).
- Looked at in the real page over a real daemon (a temporary spec, removed): the dialog over a view of the person's own
  with rules, over the pack's `collide/plan/spikes` and over `ready`. Each showed the sentence, both steps and the
  closing line; the key blocks fit the popover.

### Decisions for the owner

- A base with no key that picks tasks (no `where`, `include`, `closure` or `over`) lists nothing. The dialog shows
  `where: true` (as the mock does) and `saveOf` writes `where: 'true'`, so the saved view shows what it says. The
  alternative is to write nothing and save an empty view. Recommend as built.
- The closing line over a built-in reads "It follows Collide's own rule for ready." in place of "A later change to
  <name> does not change it", which is false there. The words are mine, not the approved ones. Recommend keeping
  them; say if you want others.
- The first step for a built-in is headed "Its rules, copied in" as for any view, with `over: ready` under it. The
  built-in's rule is not copied, but one heading keeps the dialog the same. Alternative: "Its rule".
- The default name follows the mock (coordinator, at review): "Search: <words>" when words are searched for, else
  "<the view's name>, filtered" over a view (the pack's part left off, as a saved name has no `/`), else "My view"
  over the whole board. It is set when the box opens (`defaultNameOf`, three tests in `filters-model.test.ts`).
- The ask chip's Save keeps its refusal of built-in views and of views with `include` or `closure` (see Built).
  Recommend widening it in its own item.

### Not done, by design

- The ask chip's Save as View over a built-in view or a view with `include` or `closure`: it still refuses.
- The superseded view and the other pack views of the stage: `ts-0283-ej` and later items.
- Plan text: none proposed.
