---
id: ts-0281-um
kind: task
status: done
title: "App: drawer callouts and the new links"
owners: []
links:
  - { type: blocked-by, to: ts-0280-sf }
---

## Goal

Stage 6d, the board as mock round 14 draws it (notes 89 to 96): the task drawer shows what a task's own flow fields say,
above its parts, in callouts, and lists the new links both ways. This item builds the callouts and the link parts. The
decisions list is `ts-0282-ba`. The drawer stays read only.

Today `partsOf` in `app/src/drawer/model.ts` makes one `links` part from `linkRows` (every link but the blocking ones
and an outgoing `part-of`, named by type going out and by the type's `inverse` coming in), and `DrawerView.tsx` draws
the parts. There is no area above the parts. `Callout` (`app/src/components/callout.tsx`, tones `info`, `warning`,
`error`) is the restyle's component for this (`ts-0269-ak`).

## Success criteria

- Above the parts, up to three callouts, in this order (mock `flowTopHtml`):
  1. The wait: for a task in `review` with `fields.waiting`, a callout headed "Waiting on you: <clears>" (`person`),
     "Waiting on an agent: ..." or "Waiting outside: ...", with "Set by <who>. It clears when the task leaves review."
     Without `waiting_by` (split D1) the sentence is "It clears when the task leaves review." alone. The callout has
     three tones, and the mock's two looks are an accented one for a person and a quiet one for the others. The builder
     picks `warning` for a person and `info` for the others, and says so. Not drawn outside `review` (notes 89, 90).
  2. Work not done and not carried: for a done task with `fields.not_carried` above 0, a `warning` callout "Done, with N
     item(s) under Not done that no task carries." and the words of the mock: the task stays done, nothing is refused,
     to keep them file each as a task this one carries, and if they are left out on purpose name the heading "Not done,
     by design" (note 92). It is a note and never blocks.
  3. A move with a reason: for a task with `fields.moved_from` and `fields.reason`, an `info` callout. "Reopened from
     Done: <reason>" when it left `done` and is not done; "Dropped from <category>: <reason>" when it is dropped (a
     fold's reason is "folded into <id>"); "Moved from <category>: <reason>" otherwise. The second line is "By <who>,
     <date>." with split D1's fields, and absent without them (notes 94, 95, 96). An id in the reason is a link that
     opens that task (`onOpenTask`).
- The link parts, one for each of: Carries (with "N of M open", counted from the linked tasks' categories as `task.get`
  gives them), Carried by, Folded into, Absorbed, Supersedes, Superseded by. Each is drawn only when it has a row, with
  the other tasks' short ids and titles, and a row opens its task. The words come from `link_types` (`inverse`), as
  `linkRows` names them today; this item adds the count and the grouping. Other link types stay in `Links`.
- A task with none of these fields or links draws as it does today.
- All text is plain text (no raw HTML from a reason; the drawer's sanitizing rule holds). A reason of 200 characters
  wraps and does not widen the drawer.

## Tests

Write first:

- `app/test/drawer.test.tsx` and a model test (`drawer-state.test.ts` is for folds; add `drawer-flow.test.tsx`): each
  callout from the fixtures `ts-0280-sf` adds; no wait callout outside `review`; the ids in a reason are links; the
  order; the link parts with the open count; none when empty.
- `partsOf` list: the new part ids exist only when they have a row.
- `app/browser/fake-drawer.spec.ts`: a done task with a not-carried heading shows the warning; a reopened task shows
  where it came from; a Carries part shows "1 of 2 open" and a click opens the carried task.
- The restyle's contrast test (`app/test/contrast.test.ts`) still passes with the callout tones used.

## Notes

- Plan: Stage 6d bullet "The board" (the drawer sentence), mock notes 89 to 96. Area: `app/src/drawer/model.ts`
  (`PartId`, `partsOf`, `linkRows`, a new `flowOf`), `DrawerView.tsx`, `components/callout.tsx`.
- The mock's second line "By you, from the review of run R-120" has no source in the stage: the provider knows only the
  actor's kind, date and run (`ApplyParams.actor`). Split D1 gives the fields; the words stay short.
- The drawer's `Got` type is the generated `TaskGetResultOutput`; no new wire field is needed if the pack's fields are
  in `got.task.fields`.
- The path back at the top of the drawer is `ts-0284-xk`. Keep the callouts below it.

### Built

- `app/src/field/flow.ts`: `actorWords` (`person` is "you", `agent` is "an agent", `run <id>` is "the agent of run
  <id>", anything else is left out). `Wait` gained `by`, read from `waiting_by`. New `Moved` and `movedOf`: the
  category left, the reason, who and the day, from `moved_from`, `reason`, `moved_by`, `moved_at`. The card and the
  drawer read the same functions.
- `app/src/drawer/model.ts`: `PartId` has `carries`, `carried-by`, `folded-into`, `absorbed`, `supersedes` and
  `superseded-by`. `Part` has an optional `note`. `flowLinks(got)` makes one entry per link part, only when it has a
  row, titled from the type going out and from `link_types.inverse` coming in; Carries has the note "N of M open",
  counted from the linked tasks' categories (not missing, not done, not dropped). `flowOf(input)` returns up to three
  callouts in order: wait, not carried, move. `piecesOf` cuts a reason into text and ids; an id is a link only when it
  is a task on the board. `linkRows` leaves out the six link types, so `Links` keeps the others.
- `app/src/drawer/DrawerView.tsx`: `FlowCallouts` draws the callouts above the parts with `Callout` (plain text only,
  `break-words`, `min-w-0`); `PartSection` shows the part's note; `PartBody` draws the six parts as link rows.
- `app/test/support/worlds.ts`: the `field-flow` world has link types with inverses, `LONG_REASON` (200+ characters)
  and the fixtures the drawer needs. The card specs are unchanged.
- Tests: `app/test/drawer-flow.test.tsx` (25: wait, not carried, move, order, link parts, parts list, none when empty,
  no raw HTML) and six specs in `app/browser/fake-drawer.spec.ts` (not-carried warning, reopened, id in a fold's
  reason opens its task, wait on a person, 200-character reason, Carries "2 of 3 open" and a click).
- Red at runtime: the unit tests failed against the old `partsOf` and no `flowOf` (empty callouts, no link parts). The
  six specs failed with `callouts={[]}` and the link parts stubbed out (count, attribute, text and visibility errors),
  and pass with the code. The contrast test passes: callout text uses the foreground colour on the tint.
- UI check: the fake-owner specs, not the real dev app. The 200-character spec asserts the drawer's width is unchanged
  and the callout has no horizontal overflow. No screenshot was read.

### Decisions for the owner

- Tone: `warning` for a wait on a person, `info` for an agent or outside, as the item asked. Alternative: `info` for
  all (quieter). Recommend keeping.
- Words for who: "you", "an agent", "the agent of run <id>". Alternative: show the raw `run <id>`. Recommend keeping.
- An id in a reason is a link only when it is a task on this board, so a stray id-like word stays text. Alternative:
  link every match and let the open fail. Recommend keeping.
- A move shows only when both `moved_from` and `reason` are set; without `moved_by` or `moved_at` the second line is
  shortened or left out. Recommend keeping.
- Link parts count "open" as not done and not dropped. A task the board cannot find counts as not open.

### Not done, by design

- The decisions list is `ts-0282-ba`. The path back is `ts-0284-xk`; the callouts sit in their own area it can go
  above.
