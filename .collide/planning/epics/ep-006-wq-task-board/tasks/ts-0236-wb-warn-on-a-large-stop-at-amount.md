---
id: ts-0236-wb
kind: task
status: done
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

### Built

By run 1 of the owner's dogfood (`ts-0223-mx`, 2026-12-01): a prompt run on the Loop page, sonnet, $0.32, 21 turns,
about 7 minutes of agent time, accepted as `30e9f42`. `LARGE_BUDGET_USD` and `largeBudgetWarning` in `budget.ts`;
the warning in muted text under the field (`PromptBox.tsx`, `aria-describedby` names it) and beside "Send back"
(`Queue.tsx`); tests under "the budget" in `loop-view.test.tsx`, seen red first.

- Not tested as written: that "Start" and "Send back" stay enabled. The server render draws an empty prompt and an
  empty words box, so both buttons are off whatever the amount. The unit tests check `aria-invalid` instead.
- The run's worktree is under `Application Support`, a path with a space, and the app's vite configs made the `@`
  alias with `URL.pathname`, which keeps the space as `%20`: vitest could not resolve `@/components/...`. The agent
  worked around it with a temporary config; the configs now use `fileURLToPath` (the coordinator, next commit).
- The agent filed that as a follow-up with `collide task create` (`ts-0239-tb`). As the plan says (0.10,
  Follow-ups), a run agent's create goes to the private root, the plan pack's data folder under the daemon's root,
  so it is in no branch and no diff: accept neither carries nor shows it. Stage 9a's "Follow-ups on review" is where
  it is shown with Keep, Fold into, Carry and Dismiss. The coordinator first wrote here that it was lost; it was not.
