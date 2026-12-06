---
id: ts-0279-gc
kind: task
status: ready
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
