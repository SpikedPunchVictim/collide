---
id: ts-0280-sf
kind: task
status: ready
title: "App: task flow chips on the cards"
owners: []
links:
  - { type: blocked-by, to: ts-0279-gc }
---

## Goal

Stage 6d, the board as mock round 14 draws it (notes 89, 90, 92 to 96; owner, 2026-12-06): the cards of the Field carry
the task flow's chips. They read the fields and links the plan pack gives (`ts-0270-ds`, `ts-0271-pd`, `ts-0273-ng`,
`ts-0275-yq`). The card is `CardButton` in `app/src/field/CardButton.tsx`, built by `cardOf` in `field/model.ts` (the
`Chip` type there has five ids today: `status`, `waits`, `unblocks`, `divergence`, `collision`). The restyle's tokens
and `Badge` are what the chips are made of (`ts-0268-wz`, `ts-0269-ak`).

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
- A card with none of these shows what it shows today; the Field's counts, columns and filter are unchanged.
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
- `app/browser/fake-field.spec.ts` or a new `fake-flow.spec.ts` (fake owner): each chip shows on its card, and the
  Waiting on you chip is not on a card in `active`.

## Notes

- Plan: Stage 6d bullet "The board", first sentence ("On a card: ..."); mock notes 89, 90, 92 to 96; the Success
  Criteria line "The chip shows the item's `clears` text".
- Area: `app/src/field/model.ts` (`Chip`, `cardOf`), `CardButton.tsx` (`chipClass`, `ChipView`), `colours.ts`
  (`chipTone`), `app/test/support/worlds.ts`.
- The mock draws the chips from its own demo ids. Real items with those numbers are other tasks: do not copy them into
  fixtures. Use made-up ids that do not exist in the plan (for example `ts-9001-aa`).
- No change to the card's column or sort. The Queue's lane for `waiting-on-me` is Stage 9d's.
