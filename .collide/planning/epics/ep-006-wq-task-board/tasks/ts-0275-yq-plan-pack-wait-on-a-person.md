---
id: ts-0275-yq
kind: task
status: done
title: "Plan pack: wait on a person, and clearing it"
owners: []
links:
  - { type: blocked-by, to: ts-0274-pa }
---

## Goal

Stage 6d, 0.10 (Task flow, "Waiting on"): an item in category `active` or `review` may carry `waiting` (`person`,
`agent` or `external`) and `clears`, the one action that ends the wait (at most 200 characters). The provider clears
both whenever the item moves out of `review`. A run's agent sets them before its run ends, and the built-in workflow's
`on_end` move to `review` keeps them (`packs/collide/pack.yaml`, `workflows.quick.on_end`).

The stage names the fields and the clearing, and no op that sets them. This item adds one (see Notes, split D5).

## Success criteria

- A new op `wait { waiting, clears }` on a task or an epic in category `active` or `review`: `waiting` is `person`,
  `agent` or `external`; `clears` is text of 1-200 characters, no control character, no space at either end. It writes
  `waiting` and `clears` (and, with split D1, `waiting_by`) in the frontmatter, replacing an earlier pair. On an item in
  another category it is refused, naming the category.
- Clearing: a `setStatus` that takes an item out of `review` removes `waiting` and `clears` in the same write. The
  stage's two sentences differ on one case (split, contradictions), so this item takes: kept when the new category is
  `review` and the old one `review` or `active`; removed on every other move. Then an `active` item that waits keeps the
  pair as `on_end` moves it to `review`, a `review` item sent back to `active` loses it, and a move to `done`, `dropped`
  or `ready` loses it.
- A pair on an item in `ready`, `done` or `dropped` found when reading the file by hand is a problem on the item, or is
  shown only in `review` (the stage: "Both show only in `review`"). This item takes: read as written, never shown
  outside `review` by the app (`ts-0280-sf`, `ts-0281-um`), and `waiting-on-me` (`ts-0277-fc`) tests the category.
- `waiting` outside the three words, `clears` without `waiting` and `waiting` without `clears` are refused when written.
- A run's agent may call `wait` (it is no person-only op). The CLI form is `collide task <id> wait waiting=person
  clears="..."`, no change to the argument mapper. `HELP` names `wait`.
- The watcher reports a task whose pair changed (`compare` diffs `fields.*`).

## Tests

Write first, in `packs/plan/test/` (a new `wait.test.ts`, with `transitions.test.ts` for the clearing table):

- `wait` on a `review` item and on an `active` one writes the pair; on a `ready` item is refused.
- The clearing table: `active -> review` (kept), `review -> active` (cleared), `review -> done`, `review -> ready`,
  `review -> dropped`, `active -> done` (all cleared), `review -> review` (nothing).
- Bad `waiting`, empty or 201-character `clears`, one without the other.
- An agent's `wait` is applied; a person's too.
- `host/tests/task_cli.rs`: the CLI form parses; `HELP` names `wait`.
- With the fake run, `on_end`'s `setStatus review` keeps the pair an agent wrote (`host/tests/` over the file-run
  helpers, fake Claude).

## Notes

- Plan: 0.10, Task flow, "Waiting on"; Stage 6d criteria 5 (the first sentence). Area: `packs/plan/src/` (a new
  `wait.ts` or a clause of `write.ts`, `provider.ts` `OPS`, `frontmatter-edit.ts`), `host/src/task_cli.rs`.
- Why a new op: the stage says an agent "sets them before it ends". An agent that moves its own task to `review` would
  do it with `setStatus` and extra arguments, but the run's `on_start` puts the item in `active` and an agent should not
  have to move it. Recommended (D5): the op `wait`. The alternative is two optional arguments on `setStatus`; it is
  smaller and puts the clearing rule in one op.
- Open in the stage, recommended: who set it (the callout says "Set by <who>", note 89). Recommended (D1): the provider
  writes `waiting_by` from the actor (`person`, `run <id>` or `agent`).
- The Queue lane `waiting-on-me` is Stage 9d's. The view is `ts-0277-fc`.

### Built

- `packs/plan/src/wait.ts` (new): the op `wait { waiting, clears }`, `WAIT_OP` (an `OpSpec`). `check`: `waiting` is
  `person`, `agent` or `external`; `clears` goes through `noteProblem` (1 to 200 characters, no control character, no
  edge space); no other argument. `prepare`: refused on any kind but a task or an epic, and on a category other than
  `active` or `review` (the message names the category). It writes `waiting`, `clears` and `waiting_by` (`movedBy` of
  the actor), replacing an earlier pair, and changes nothing when the item already reads the same three values.
- `packs/plan/src/move-fields.ts`: `WAITING`, `CLEARS`, `WAITING_BY`, `WAIT_KEYS`; `waitCleared(found, to)` returns
  the wait fields the item holds, except on a move into `review` from `review` or `active`, which keeps them;
  `clearedBy` now adds `waitCleared`; `movePlan` adds it to `drop` with and without a reason, so a `setStatus` is
  still one write; `movedBy` is exported for `waiting_by`.
- `packs/plan/src/write.ts` registers `[WAIT]: WAIT_OP`; `packs/plan/src/provider.ts` declares `wait` beside `claim`
  (`waiting` an enum of the three words, `clears` 1 to `NOTE_MAX`, both required, no other argument).
- `resolve` and `accept` (and `defer`, `reject`, through `proposalMove`) call `clearedBy`, so they clear a pair that a
  hand edit left on the item. A proposal or a question in `active` or `review` cannot be given a pair by `wait`.
- `host/src/task_cli.rs`: `HELP` names `wait`, its two arguments and when a move takes the pair away.
  `host/src/guide.rs`: a fifth `TASK_FORMS` entry `collide task <id> wait waiting=<person|agent|external>
  clears=<text>`, with "Call it before your run ends." `wait` is not in `PERSON_ONLY_OPS`. No change to the argument
  mapper, `auth.rs`, core or the app. `pnpm gen`: no change.
- The watcher: no code. A test shows a hand edit of the pair is a `diff` with `fields.waiting`, `fields.clears` and
  `fields.waiting_by`.

Tests, with the ones seen red at runtime (the code removed or stubbed, the test run, the code restored):

- `packs/plan/test/wait.test.ts` (new): writes on review, active and an epic; the three words; replaces a pair;
  idempotent; quoting; 200 characters; refused on ready, done, dropped (names the status) and on a proposal; 14
  refusals; `waiting_by` for a person, no actor, a run's agent and a lone agent; the declared op. Red: 33 failed
  before the code.
- `packs/plan/test/transitions.test.ts`: the clearing table (review to active, done, ready, dropped; active to done,
  ready, dropped; ready to review and active), a move with a reason, a run's agent, an epic, and `accept` and
  `resolve`. Red: 13 failed before the code. Kept moves (active to review, review to review) pass both before and
  after, as they must.
- `packs/plan/test/write.test.ts` and `feature-ops.test.ts`: the two lists of declared ops now hold `wait` after
  `unclaim` (they failed once `wait` was declared).
- `packs/plan/test/watch.test.ts`: the pair of a hand edit is named by field. It passes before and after: the watcher
  needed no change, which the item says.
- `host/tests/task_cli.rs`: `help_names_wait_and_says_what_it_takes` (red before `HELP`);
  `wait_writes_the_pair_and_who_set_it_on_an_active_item_and_a_move_to_review_keeps_it` and
  `wait_on_a_ready_item_is_refused_naming_the_category` (red with `wait` unregistered and `waitCleared` stubbed to
  return nothing).
- `host/tests/daemon_follow_ups.rs`:
  `a_runs_agent_may_call_wait_and_its_pair_is_kept_by_the_move_to_review_that_ends_its_run` and
  `a_person_sending_a_waiting_item_back_to_active_takes_the_pair_away` (both red with the same stub).
- `host/src/guide.rs`: `the_guide_tells_an_agent_it_may_call_wait_and_wait_is_no_person_only_op`, and the form checks
  now cover the fifth form. Not seen red: written with the form.
- Checks: `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all
  --check` clean; `cargo nextest run --workspace` 6240 passed, 1 skipped; `pnpm typecheck`, `pnpm check`, `pnpm
  --filter @collide/app build` and `pnpm build:packs --out <temp>/packs` clean; `pnpm test`: the Playwright suite
  336 passed, 4 skipped (bridge and fake-owner specs in it), `arch-plan-tests` 519 passed, `packs/plan` 1203 passed
  after the two list tests above were fixed.

### Decisions for the owner

- The fake-run test the item asks for is a deviation. A quick run moves only scratch tasks (`ScratchSource`), so fake
  Claude cannot reach a plan item's `on_end`. The daemon test does what `on_end` does instead: the run's agent
  (`ask_as(Some(RUN))`) calls `wait`, then `setStatus review`, and the pair is kept. Alternative: wait for Stage 8,
  where the engine runs `on_end` for plan items, and test it with fake Claude there. Recommend: keep this test, and
  add the fake-run one in Stage 8.
- `wait` is for a task or an epic only. A proposal and a spike also have `active` or `review` categories, but the
  stage names a task's wait. Alternative: allow every kind with such a category. Recommend: as built; widening is one
  check.
- Every move clears the pair except into `review` from `active` or `review`: `done`, `dropped`, `ready`, `backlog` and
  `active` all take it, whatever op makes the move (`setStatus`, `fold`, `accept`, `resolve`, `defer`, `reject`). A
  pair found by hand on `ready`, `done` or `dropped` is read as written, and the next move of that item takes it away.
- A repeat `wait` by another actor with the same words rewrites `waiting_by` (a change), by the same actor it is
  nothing. Recommend: as built.
- Plan text: the stage's two clearing sentences are replaced by "kept on a move into review from review or active,
  removed on every other move" at stage end, as the item said. Also add `wait` to the op list of 0.10.

### Not done, by design

- The `waiting-on-me` view: `ts-0277-fc`. Chips and callouts that read `waiting`, `clears` and `waiting_by`:
  `ts-0280-sf` and `ts-0281-um`. The briefs that tell a build's agent to call `wait`: `ts-0285-jp`.
- A fake-Claude run that ends with `on_end` on a plan item: Stage 8 (see the first decision).
- A problem on the item for a pair found by hand on `ready`, `done` or `dropped`: none is raised. The app reads the
  category (the items above).

