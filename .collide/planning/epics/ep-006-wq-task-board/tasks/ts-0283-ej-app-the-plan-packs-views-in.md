---
id: ts-0283-ej
kind: task
status: done
title: "App: the plan pack's views in the view menu"
owners: []
links:
  - { type: blocked-by, to: ts-0282-ba }
---

## Goal

Stage 6d, the board as mock round 14 draws it (note 97; owner, 2026-12-06): the plan pack's views are in a group of
their own in the view menu, under their own heading, each with a line in words. Its rule shows on hover. Waiting on me,
Reopened, Superseded and Done with carries come from `ts-0277-fc`. The group is every view whose source is a pack, so
`spikes`, `decisions-needed` and `follow-ups` join it.

Today `ViewPicker` (`app/src/tasks/ViewPicker.tsx`) lists one flat set: `rowsOf` merges a person's view with its shared
copy, and `viewSource` writes a sub-line "from <pack>" under a pack's view. A view has no description (`ts-0278-ae` adds
`description`).

## Success criteria

- The view menu has three groups, in this order, each under a heading: the board's own (All tasks, the built-in views,
  the person's and the repo's views, as now), then "From the plan pack" (every view whose `source.type` is `pack` and
  whose pack is the plan pack; another pack's views get a heading with its own name). A group with no view is not drawn.
- Each pack view is one row with its title, a line in words (`ViewEntry.view.description`), and its rule on hover (the
  `where` text, plus `filter` or `over` when it has them), in a tooltip that a keyboard user reaches too. The sub-line
  "from <pack>" is dropped in this group, since the heading says it. A view with no description shows its rule's first
  words only if the builder finds that readable; otherwise no line.
- The lines are the plan pack's own, in `packs/plan/pack.yaml` (`description:` on each of its seven views), written in
  plain words, one line each, 200 characters at most. Suggested, from the mock: Waiting on me ("In review, and waiting
  on you"), Reopened ("Moved out of done, with the reason"), Superseded ("Replaced by another item"), Done with carries
  ("Done, and work it carries is still open"). The builder writes the three older ones.
- A pack view shows its title as the mock does: "Waiting on me", "Reopened", "Superseded", "Done with carries" (a title
  from the view's name: `waiting-on-me` becomes "Waiting on me"; `wordsOf` in `field/model.ts` already does this for
  field names).
- Choosing one selects it as any view (`onPick`), and the Tasks page lists its members. A view with an error shows it as
  today ("has an error").
- The saved-view and snapshot rows keep working: the "Snapshots" part, Share with team, and Replace are unchanged.

## Tests

Write first:

- `app/test/field-page.test.tsx` or a new `view-picker.test.tsx`: the groups and their order; the pack group lists the
  pack's views with their lines; no group when empty; the rule in the tooltip; another pack's group; a view with no
  description.
- `app/test/field-model.test.ts`: the title from a name.
- `app/browser/fake-filters.spec.ts`: open the menu, pick Waiting on me, and the Tasks page lists the fixture's waiting
  task and no other.
- `packs/plan/test/provider.test.ts` (manifest): every view has a `description` of at most 200 characters.
- A world with the four views in `app/test/support/worlds.ts`.

## Notes

- Plan: Stage 6d bullet "The board" ("The plan pack's views in a group of their own in the view menu"); note 97.
- Area: `app/src/tasks/ViewPicker.tsx` (`viewSource`, `rowsOf`), `field/types.ts` (`ViewEntry`), `packs/plan/pack.yaml`.
- The `description` key is `ts-0278-ae`'s (open, split D10). If it is not built, the lines live in a small table in the
  app keyed by view name, and the builder says so. The table is worse (a pack that is not the plan pack has no lines).
- Where a view with a `queue: true` shows its lane is Stage 9d's. This menu does not show it.

### Built

- `app/src/tasks/ViewPicker.tsx`: the menu has the board's own views (`All tasks`, built-in, personal, repo) under
  "Views of <board>", then one group for each pack under its own heading, the plan pack's ("From the plan pack") first
  and the others by name ("From the <pack> pack"). A group with no view is not drawn. New: `packGroupsOf`, `ruleOf`
  (the `where` text alone, or each of `over`, `where`, `filter` named, on one line). A pack row shows its title
  (`viewTitle`), the view's `description` as its line, and no "from <pack>" line; an error adds "has an error" to the
  line. The rule is in a Radix `Tooltip` around the row's button (`TooltipProvider` inside `ViewPickerBody`), so it
  shows on hover and on keyboard focus. Choosing, Share with team and the snapshot rows are as they were.
- `app/src/tasks/model.ts`: `viewTitle`: the last part of a name, `-` and `_` as spaces, first letter raised
  (`collide/plan/waiting-on-me` is "Waiting on me").
- `packs/plan/pack.yaml`: `description:` on all seven views. The four flow views use the mock's words; the three older
  ones are new ("Short trials that answer one question before a build", "Questions waiting for an answer, and proposals
  waiting for a verdict", "Work an agent raised that nobody has kept or dismissed yet").
- The daemon already sends `description` with the view (`ViewEntry.view` is the core `View`), so no Rust change.
- Tests: `app/test/view-picker.test.tsx` (new: groups and order, lines, no empty group, another pack's group, no
  description, error, selected row, `ruleOf`); `app/test/field-model.test.ts` (`viewTitle`);
  `app/test/field-page.test.tsx`
  ("says where each view is kept" now expects the heading, not "from collide/plan");
  `packs/plan/test/pack-views.test.ts` (a line of at most 200 characters on each view, and the mock's four lines);
  `app/test/support/worlds.ts` (`packViewsWorld`, world `field-pack-views`: the flow world with the four views and a
  repo view); `app/browser/fake-filters.spec.ts` (the group, its lines, the rule on hover and on focus; picking Waiting
  on me lists the two waiting tasks and no other).
- Red at runtime: against a stub (`viewTitle` returns the name, `ruleOf` returns ''), 16 failed: all five `viewTitle`
  cases, eight of the group tests and the three `ruleOf` tests. Against the old `pack.yaml`, 5 of the 6 new manifest
  tests failed. With the tooltip rule blanked, the hover/focus spec failed on the missing tooltip. The pick spec was not
  run against the old menu: it looks for a "Waiting on me" row, which the old menu did not have.
- Checks: `pnpm typecheck`, `pnpm test` (app unit; Playwright 355 passed, 4 skipped; plan pack 1248 passed),
  `pnpm --filter @collide/app build`, `pnpm build:packs`, `pnpm check`, `cargo build --workspace`, `cargo clippy`
  (`-D warnings`) and `cargo fmt --check` all pass. No Rust changed, so nextest was not run.
- UI check, real dev app (`pnpm look start --app`): the menu shows "Views of larder" with All tasks, ready and
  bottlenecks, then "From the plan pack" with Decisions needed, Follow ups and Spikes as titles. That app's daemon has
  the staged pack from before this change, so it showed no lines and not the four flow views. The tooltip could not be
  reached there: `drive` has no hover and its Tab key did not move focus. The fake-owner spec covers both.

### Decisions for the owner

- A pack view with no description shows no line. Alternative: the first words of its rule. A rule is an expression,
  not words, so I left it out. Recommend as built.
- The tooltip has the rule only: the `where` text alone, or `over: ..`, `where: ..`, `filter: ..` when there is more
  than one part. Alternative: always labelled. Recommend as built (the mock shows the `where` text).
- Another pack's group is headed "From the <pack name> pack" with its full pack name, after the plan pack's. The plan
  pack is `collide/plan` by name. Recommend as built.
- The header button and the Tasks page's heading showed a pack view's full name (`collide/plan/waiting-on-me`), as they
  did for `spikes`. The coordinator changed it in this item, as the mock names it: `shownName` in `field/model.ts`
  titles a name with a `/` (a pack's view) and leaves any other as named. `headingOf` uses it (the header button and
  the heading), and so does `saveFromOf`, so the Save box says "the plan pack's view Waiting on me" and its default
  name is "Waiting on me, filtered". The rules written to the file keep the full name.
- The manifest test is in `packs/plan/test/pack-views.test.ts`, where the other manifest tests are, not in
  `provider.test.ts` as the item says.

### Not done, by design

- The lane of a view with `queue: true`: Stage 9d.
