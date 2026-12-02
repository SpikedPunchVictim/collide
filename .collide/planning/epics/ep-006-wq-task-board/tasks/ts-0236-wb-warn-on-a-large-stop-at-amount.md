---
id: ts-0236-wb
kind: task
status: ready
title: "Warn on a large Stop at amount"
owners: []
links:
  - { type: blocked-by, to: ts-0235-bk }
---

## Goal

The Loop page's "Stop at $" field (`ts-0235-bk`) takes any amount above zero, so 250 typed for 2.50 lets a run spend
$250 with no word on the page. Above $10.00 the page says so and still lets the run start. Run 1 of the owner's
dogfood (`ts-0223-mx`); the owner chose the amount and the words (2026-12-01).

## Success criteria

- `app/src/loop/budget.ts` has the line it warns above, `$10.00`, as one named constant, and a function that gives
  the warning for an amount, or null: "More than $10.00: check the amount." for an amount above $10.00, null for
  $10.00 or less and for a field that is not an amount (that already has its problem).
- In `app/src/loop/PromptBox.tsx` the warning shows under the field where a problem shows now, in the muted text
  colour, not the error colour. The field is not marked invalid (`aria-invalid` stays false) and "Start" stays
  enabled. The field's `aria-describedby` names the warning while it shows.
- On the review card (`app/src/loop/Queue.tsx`), beside "Send back", the same warning shows after "The send-back
  stops at $…" when the amount is above $10.00. "Send back" stays enabled.
- Nothing else changes: the amount sent, the problems' words, the default 2.50.

## Tests

- Unit, in `app/test/loop-view.test.tsx` beside the tests under "the budget": 10.01 and 250 show the warning, with
  start enabled and no `aria-invalid="true"`; 10 and 2.50 show no warning; "abc" shows its problem and no warning; a
  review card with 250 in the field shows the warning beside "Send back".
- Run only these, from the repository root:

```sh
pnpm --filter @collide/app exec vitest run test/loop-view.test.tsx
pnpm typecheck
```

## Notes

- TypeScript only: no Rust, no cargo, no browser test, no new dependency.
