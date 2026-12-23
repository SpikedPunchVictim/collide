---
id: ts-0280-sf
kind: task
status: done
title: "App: task flow chips on the cards"
owners: []
links:
  - { type: blocked-by, to: ts-0279-gc }
---

## Goal

Stage 6d, the board as mock round 14 draws it (notes 89, 90, 92 to 96; owner, 2026-12-06): the cards of the Tasks page
carry the task flow's chips. They read the fields and links the plan pack gives (`ts-0270-ds`, `ts-0271-pd`,
`ts-0273-ng`, `ts-0275-yq`). The card is `CardButton` in `app/src/tasks/CardButton.tsx`, built by `cardOf` in
`field/model.ts` (the `Chip` type there has five ids today: `status`, `waits`, `unblocks`, `divergence`, `collision`).
The restyle's tokens and `Badge` are what the chips are made of (`ts-0268-wz`, `ts-0269-ak`).

## Success criteria

- A task in `review` whose `fields.waiting` is `person` shows "Waiting on you: <clears>", in the colour of what needs
  the person (the Queue's: the restyle's state map), the `clears` text clipped to the card's width, the whole of it in
  the chip's title (note 89). `agent` shows "Waiting on an agent: <clears>" and `external` "Waiting outside: <clears>"
  in the muted grey, and neither needs the person (note 90). A task not in `review` shows none, whatever its fields say.
- A done task with `fields.open_carries` above 0 shows "Carries N open" in the info tone (note 93). It never changes the
  card's column: carried work does not hold a task open.
- A done task with `fields.not_carried` above 0 shows "N not done, not carried" in the warning tone (note 92). A done
  task with a `### Not done, by design` heading never does (the pack's number is 0; `ts-0273-ng`).
- A task outside `done` with `fields.moved_from` `done` shows "Reopened", with the reason in its title (note 96).
- A task with an outgoing `folded-into` link shows "Folded into <short id>" (note 94). A task with
  `fields.superseded_by` shows "Superseded by <short id>" (note 95). The short id is the one the card shows
  (`shortIdOf`).
- Every chip is words, never colour alone, and each tone has its token (`chipClass`, `chipTone` in `field/colours.ts`;
  the exhaustive `switch` in `CardButton.tsx` must be extended, not given a default). The order of the chips: status,
  waiting, carries, not done, reopened, folded, superseded, then the existing blockers and hub chips. (Inferred from the
  mock's `flowChips`; say so if the builder changes it.)
- A card with none of these shows what it shows today; the Tasks page's counts, columns and filter are unchanged.
- The chips read from the list's task (`Task` in `field/types.ts`: `fields` and `links`), with no extra call. If the
  list does not carry `fields` for a source, the builder says which call the card needs, and does not add a call per
  card.

## Tests

Write first:

- `app/test/field-model.test.ts`: `cardOf` over tasks built from the fixture's shapes: each chip and its text; the wait
  clipped and titled; no wait chip outside `review`; `Reopened` with and without a reason; no chip on a plain task; the
  order.
- `app/test/field-page.test.tsx` (or a card test): the rendered chip has its tone attribute (`data-tone`) and its words;
  a flow chip beside a `waits` chip.
- A plain fixture world in `app/test/support/worlds.ts` (a "flow" world, also used by `ts-0281-um`, `ts-0282-ba`): one
  task for each case above, with the fields and links the pack gives.
- `app/browser/fake-tasks.spec.ts` or a new `fake-flow.spec.ts` (fake owner): each chip shows on its card, and the
  Waiting on you chip is not on a card in `active`.

## Notes

- Plan: Stage 6d bullet "The board", first sentence ("On a card: ..."); mock notes 89, 90, 92 to 96; the Success
  Criteria line "The chip shows the item's `clears` text".
- Area: `app/src/tasks/model.ts` (`Chip`, `cardOf`), `CardButton.tsx` (`chipClass`, `ChipView`), `colours.ts`
  (`chipTone`), `app/test/support/worlds.ts`.
- The mock draws the chips from its own demo ids. Real items with those numbers are other tasks: do not copy them into
  fixtures. Use made-up ids that do not exist in the plan (for example `ts-9001-aa`).
- No change to the card's column or sort. The Queue's lane for `waiting-on-me` is Stage 9d's.

### Built

- `app/src/tasks/flow.ts` (new): the readers of the pack's flow fields, shared with the drawer items (`ts-0281-um`,
  `ts-0282-ba`): `waitOf` (review only; `person`, `agent` or `external` with a non-empty `clears`), `openCarriesOf` and
  `notCarriedOf` (done only; a whole number above 0, else 0), `reopenedOf` (not done, `moved_from` `done`, with the
  reason or null), `foldedIntoOf` (the `folded-into` link), `supersededByOf`, and `WAIT_WORDS`. A value that is not
  what the pack writes is left out. No import of the model, so no cycle.
- `app/src/tasks/model.ts`: `Chip` has six new ids (`wait`, `carries`, `not-carried`, `reopened`, `folded`,
  `superseded`) and the optional `title`, `lead`, `clip`, `person`. `flowChips` builds them and `cardOf` puts them after
  the status chip and before the blockers and hub chips. `shortIdOfKey` is new (`shortIdOf` calls it): a link names a
  task by a key or by a bare id, so `Folded into` and `Superseded by` show the short id the card shows. No call is
  added: `task.list` already carries `fields` and `links`.
- `app/src/tasks/colours.ts`, `chipTone`: the exhaustive `switch` is extended (no default). `wait` is warning for a
  person and neutral otherwise; `carries` info; `not-carried` warning; `reopened`, `folded`, `superseded` neutral.
- `app/src/tasks/CardButton.tsx`: `chipClass` extended the same way. A wait on the person is `Badge variant="warning"`
  (the Queue's host chip); other waits are muted. A wait chip draws `lead` and a truncated `clip` inside the card's
  width, and every chip with a `title` has it as its tooltip.
- `app/test/support/worlds.ts`: `flowWorld` (registered as `field-flow`): made-up ids `ts-9001-aa` to `ts-9015-oo`.
- Tests: `app/test/field-model.test.ts` (new `describe` "the flow chips of a card", 12 tests),
  `app/test/field-page.test.tsx` (new `describe`, 5 tests: tone, words,
  title, a wait before `Waits on 1`, no chip on a plain card),
  `app/browser/fake-flow.spec.ts` (5 specs, including the clipped text staying inside the card and no wait chip in
  `Active`).
- Seen red at runtime: with the code absent, the 13 new unit tests that touch a flow chip failed (the rest of the 17
  pass by design: plain task, odd values, a non-review wait). With the `flowChips` call in `cardOf` commented out, all 5
  Playwright specs failed. Green after.

### Decisions for the owner

- The order of the chips is the one the item inferred from the mock (status, wait, carries, not done, reopened, folded,
  superseded, then blockers and hub chips). Unchanged. Recommend keeping it.
- A wait chip is shown only for a task in `review` with a valid `waiting` and a non-empty `clears`. The pack requires
  both, so a pair missing one is a hand edit; it shows nothing. Alternative: show the words alone. Recommend as built.
- `Reopened` is shown for any category but `done` (so a reopened task that is now dropped shows it too, as the mock
  does). Alternative: only for tasks that are open. Recommend as built.
- The `folded` and `superseded` chips carry no title; the mock has none. The drawer (`ts-0281-um`) says the rest.

### Not done, by design

- The drawer's callouts and the decisions list read the same helpers: `ts-0281-um` and `ts-0282-ba`.
- A look at the cards in the real dev app: the fixture board has no task with these fields, so the fake-owner spec is
  the check (its pages ran in Chrome, and it measures the clipped text inside the card).
