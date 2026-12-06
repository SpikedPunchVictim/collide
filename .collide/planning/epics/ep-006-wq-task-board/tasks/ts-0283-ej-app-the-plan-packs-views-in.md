---
id: ts-0283-ej
kind: task
status: ready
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

Today `ViewPicker` (`app/src/field/ViewPicker.tsx`) lists one flat set: `rowsOf` merges a person's view with its shared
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
- Choosing one selects it as any view (`onPick`), and the Field lists its members. A view with an error shows it as
  today ("has an error").
- The saved-view and snapshot rows keep working: the "Snapshots" part, Share with team, and Replace are unchanged.

## Tests

Write first:

- `app/test/field-page.test.tsx` or a new `view-picker.test.tsx`: the groups and their order; the pack group lists the
  pack's views with their lines; no group when empty; the rule in the tooltip; another pack's group; a view with no
  description.
- `app/test/field-model.test.ts`: the title from a name.
- `app/browser/fake-filters.spec.ts`: open the menu, pick Waiting on me, and the Field lists the fixture's waiting task
  and no other.
- `packs/plan/test/provider.test.ts` (manifest): every view has a `description` of at most 200 characters.
- A world with the four views in `app/test/support/worlds.ts`.

## Notes

- Plan: Stage 6d bullet "The board" ("The plan pack's views in a group of their own in the view menu"); note 97.
- Area: `app/src/field/ViewPicker.tsx` (`viewSource`, `rowsOf`), `field/types.ts` (`ViewEntry`), `packs/plan/pack.yaml`.
- The `description` key is `ts-0278-ae`'s (open, split D10). If it is not built, the lines live in a small table in the
  app keyed by view name, and the builder says so. The table is worse (a pack that is not the plan pack has no lines).
- Where a view with a `queue: true` shows its lane is Stage 9d's. This menu does not show it.
