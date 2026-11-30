---
id: ts-0235-bk
kind: task
status: done
title: "A prompt run's budget, and its cost on the review card"
owners: []
links:
  - { type: blocked-by, to: ts-0234-md }
---

## Goal

A run started from the Loop page (`app/src/loop/`) has no spend cap and shows no cost. `run.start`'s params
(`RunStartParams`, `core/src/owner/run.rs`) carry no budget, and the prompt run's `Begin` passes `budget_usd: None`
(`host/src/file_run/quick_run.rs`), though a file run's budget already works end to end: `collide run --budget`,
the remaining budget passed per phase as Claude's `--max-budget-usd`, and a phase that settles on
`error_max_budget_usd` (`host/src/file_run.rs`). The cost is only on the run's record, read from a terminal.
Found while writing `ts-0223-mx`'s checklist; the owner chose to build this before the dogfood starts, so its $10
cap is held by the app, not by hand (2026-11-29).

## Success criteria

- The Loop page has a "Stop at $" amount beside the prompt's start button, filled with 2.50. A start always carries
  a budget: an empty, zero, negative or non-numeric amount disables start and says why, next to the field. The
  amount goes to `run.start` as `budget_usd`; the daemon refuses a missing-but-required or invalid one with a
  problem, as other bad params are refused.
- A send-back (re-prompt) carries a budget the same way, from the same field.
- The prompt run passes the budget to `Begin`, so it reaches Claude as `--max-budget-usd` exactly as a file run's
  does. A run that reaches its budget settles as a file run's does, and the page says so in words ("Stopped at its
  budget of $2.50"), with its work left to review or discard as any finished run's is.
- While a run works, the page shows its cap ("Stops at $2.50"). When it has finished, its review card shows its cost
  from the run's record ("Cost $0.84"), and a sent-back run's card shows its own cost. A cost that is not known yet
  shows nothing, never $0.00.
- Older clients and records: a `run.start` with no `budget_usd` from a caller other than the page (the test bridge,
  `collide` commands) behaves as today, if any such caller exists; the builder says which callers there are.

## Tests

- Core: `RunStartParams` takes and round-trips `budget_usd`; a non-positive or non-finite amount is a problem.
- Host, against the fake Claude: a prompt run started with a budget passes `--max-budget-usd` with that amount; a
  fake that settles with `error_max_budget_usd` leaves the run stopped on its budget with its worktree and review
  item intact; the cost on the record is what the page reads.
- App unit: the field's default, its validation and the disabled start; the cap line while running; the cost on the
  review card; the budget-stop words.
- Browser, fake owner: start with a changed amount, the call carries it; a finished run's card shows its cost.

## Notes

- Stage 3c's Loop page and `collide/quick`'s hard-coded sequence; Stage 9a replaces both later, and this field moves
  with launch there. Owner decision (2026-11-29), recommendation taken: build it first, then `ts-0223-mx`.
- No new dependency. No real `claude` in tests; the test rule of `ts-0214-rz`'s Notes holds.

### Built

What changed, by file.

- Core: `core/src/owner/run.rs` gives `RunStartParams` (so `run.preview` too) an optional `budget_usd`, and
  `RunRecordResult` an optional `budget_usd` (the cap the run started with). `core/src/owner/queue.rs` gives
  `QueueAnswer::Reprompt` an optional `budget_usd`. `schemas/` and `packages/pack-sdk/src/generated/` are regenerated
  with `pnpm gen`. `core/tests/owner_protocol.rs` round-trips all three.
- Host: `host/src/file_run/quick_run.rs` passes `params.budget_usd` to `check_agent` and to `Begin`, so the prompt run
  reaches Claude as `--max-budget-usd` as a file run does, and an amount that is not above zero is refused with a
  problem before anything starts (`budget_problem` in `host/src/file_run.rs`, shared with the file run's check).
  `host/src/file_run/reprompt.rs` takes the answer's budget, refuses a bad one and leaves the item, and otherwise caps
  the send-back at it. `host/src/daemon.rs` fills `RunRecordResult.budget_usd` from the live run (`budget_of`).
  `host/src/run_cli.rs` only had a test helper to fix.
- App: new `app/src/loop/budget.ts` (`parseBudget`, `costWords`, `dollarsWords`). `state.ts` holds the field's text
  (`budget`, default `2.50`) and the run's `record`. `loop.ts` has `setBudget`, sends `budget_usd` with `run.start` and
  with a re-prompt, refuses a bad amount without any call (and before the scratch task is made), and reads
  `run.record` for the run on the card (null when the daemon has none). `PromptBox.tsx` has the "Stop at $" field and
  the reason beside it. `RunCard.tsx` says "Stops at $2.50" while the run works and "Stopped at its budget of $2.50"
  after a budget stop. `Queue.tsx`'s review card shows "Cost $0.84" and, beside Send back, where the send-back stops
  or why it cannot be sent.
- Tests: host `host/tests/adapters/claude/quick_run.rs` and `reprompt.rs` (and a one-line fix in `discard.rs`); app
  `app/test/loop-page.test.ts`, `loop-view.test.tsx`, `board-last-opened.test.ts`, `support/loop-world.ts` (a
  `run.record` handler, `runRecord`, `turn`), `support/worlds.ts` (`run-cost`, `run-budget-stop`), and the new
  `app/browser/fake-budget.spec.ts`.

Decisions where the item left room.

- `budget_usd` is optional on the wire, so the item's "refuses a missing-but-required one" is not done: a start with
  none has no cap, as before. The page always sends one. Making it required fits Stage 9a, when launch is rebuilt.
- A prompt run that reaches its budget is stopped by the daemon itself. A file run leaves a Stop-only item, which for
  a prompt run would be a click with one answer. The phase pauses, the daemon then stops the run, records the phase's
  failure as `budget` and pushes the review item, whose title says it stopped at its budget. Its worktree stays, and
  Re-prompt and Discard are offered.
- A send-back with no amount (a caller other than the page) keeps the cap of the run it follows, whole, since its
  earlier spend does not carry over. With an amount it uses that amount.
- The page reads the cost from `run.record`'s `turn` and `step` calls. Turns that did not report a cost make it
  "at least"; none reported shows nothing. A cost of zero that was reported shows as $0.00.
- "Stops at" and the budget stop's amount come from the live run, so after a daemon restart the record has no cap:
  the page then says "Stopped at its budget" with no amount and no "Stops at" line.

Callers of `run.start` or a re-prompt that send no budget: the host's own tests, the real-bridge browser spec
`app/browser/changes.spec.ts` (it calls `run.start` over the generic `rpc`), and any other client of the socket. They
run uncapped as before, with no `--max-budget-usd`. `collide run` uses `run.start_file`, which had `--budget` already.

Red first: core's new test failed to compile until the field existed, and the committed schemas failed until `pnpm gen`.
Host: with the fields in place but not wired, three of the four `quick_run` budget tests and all three `reprompt`
budget tests failed on their assertions. App: the unit tests in `loop-page.test.ts` and `loop-view.test.tsx` failed
(32 tests) before `budget.ts` and the page changes. `fake-budget.spec.ts` was written after the unit tests were
green, so it was not seen red.

Not done: a send-back that later pauses for a usage limit works out what is left of its cap from the whole session's
total, not from its own spend, because spend is only recorded at a pause. The edge is left as it was.

Coordinator's fixes before the commit: `budget_of` returned a `let` binding (clippy `let_and_return`); the field's
message quotes the typed text in straight quotes, not backticks, so the unit test expects them HTML-escaped.
