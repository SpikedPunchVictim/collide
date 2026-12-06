---
id: ts-0270-ds
kind: task
status: done
title: "Plan pack: a reason on a move"
owners: []
links:
  - { type: blocked-by, to: ts-0269-ak }
---

## Goal

Stage 6d, 0.10 (Task flow, "A reason on every non-plain move"): the plan pack's `setStatus` takes an optional `reason`
of 1-200 characters. With a reason it writes `reason` and `moved_from`, the category the item left. A run's agent that
moves an item out of `done` without one is refused. Today `setStatus` (`SET_STATUS` in `packs/plan/src/write.ts`) takes
`status` or `category` and nothing else (`onlyKeys(args, ['status', 'category'])`), and writes the status line alone
(`setStatusLine` in `frontmatter-edit.ts`).

Dismiss is this op with `category: dropped`. The app's Dismiss button and the review's four answers are Stage 9a's.

## Success criteria

- `setStatus` takes `reason`: text of 1-200 characters, no line break or other control character, no space at either end
  (the rule `claimant` has: `CONTROL`, `RUN_MAX`-style limits in `create.ts` and `op-util.ts`). A longer or empty one is
  refused with a message that names `reason`.
- With a `reason`, the item's frontmatter gets `reason: <text>` and `moved_from: <category the item left>`, in the same
  write as the new status, under the same `expected` check. Both are plain fields (`item.fields`, so `fields.reason` and
  `fields.moved_from` on the task). A move to the status the item already has stays "nothing" and writes neither.
- Who must give one (0.10's table, the column "a reason to move an item out of `done`"): when `actor.kind` is `agent`
  and the item's category is `done` and the new category is not, the op is refused without a `reason`, and the refusal
  names `reason`. The app (a person) and the CLI from a terminal (`actor.kind` person) may move it without one. An
  agent's move that does not leave `done` needs none.
- Open in the stage (see Notes): what happens to `reason` and `moved_from` on a later move, which kinds take `reason`,
  and whether `moved_by` and `moved_at` are written. This item takes the recommendations of the Notes.
- `collide task <id> setStatus category=ready reason="..."` works from the CLI with no change to the argument mapper
  (`host/src/task_args.rs` reads the declared schema). The CLI's `HELP` in `host/src/task_cli.rs` gets one line that
  names `reason`.
- `task.get` lists `reason` among the op's declared arguments, so the app can offer it (`OpDecl`).

## Tests

Write first, in `packs/plan/test/` (helpers in `helpers.ts`, `fakes.ts`; the style of `transitions.test.ts`):

- A person's `setStatus` with a reason writes `reason` and `moved_from`; the file's other lines are unchanged.
- A 200-character reason is written; a 201-character one, an empty one and one with a line break are refused.
- An agent's move out of `done` with no reason is refused and names `reason`; with one, it is written; an agent's move
  from `ready` to `active` with none is applied.
- A person's move out of `done` with none is applied and writes neither field (or, per the Notes, clears them).
- A stale `expected` (the item changed between read and write) is refused as other writes are.
- `host/tests/task_cli.rs`: the `HELP` text names `reason`; `setStatus ... reason=...` reaches the provider.

## Notes

- Plan: 0.10, Task flow, the third bullet and its table; Stage 6d criteria 2. Area: `packs/plan/src/write.ts` (`OPS`,
  the `setStatus` spec), `frontmatter-edit.ts`, `item.ts` (`readItem` keeps unknown fields in `fields`),
  `host/src/task_cli.rs`.
- The daemon is told who asked as `person` (the app, the CLI from a terminal) or `agent` (a run's agent or a workflow;
  `told_who_asked` in `host/src/daemon.rs`). The provider cannot tell the Desk from a run's agent. The Desk does not
  exist before Stage 9e, whose tests cover its reason rule (Stage 6d's own text). Nothing to build for it here.
- Open in the stage, recommended (split decisions D1 to D3):
  - D2: after a later move, `reason` and `moved_from` stay as written until the item moves to `done`, which removes
    both. A move with no reason leaves them. So `reopened` (`ts-0277-fc`) lists an item from its reopening until it is
    done again.
  - D3: every kind takes `reason`, including a question or a spike (Dismiss of a question is a `setStatus` to
    `dropped`). `moved_from` is a category, read with `stateOf` in `item.ts`.
  - D1: the callout "By <who>, <date>" (note 96) needs a writer and a date. The stage names none. Recommended: write
    `moved_by` (`person`, or `run <id>`, or `agent` when the actor has no run) and `moved_at` (the actor's `at` date)
    beside `reason`.
- No change to the daemon's walls here: `setStatus` is no person-only op (`PersonOnlyOp` in `host/src/auth.rs`).
- Do not add `reason` to `create`. A fold sets its own reason (`ts-0272-ru`).

### Built

No wire type changed, so no `pnpm gen`. Everything is in `packs/plan` and the CLI's help text.

- `packs/plan/src/move-fields.ts` (new). `movePlan(found, to, reason, context)` says what a `setStatus` writes
  beside the status: with a reason, `reason`, `moved_from` (the category the item left, from `stateOf`), `moved_by` and
  `moved_at`, and it takes away any of the four that an older move wrote and this one does not (a call with no date).
  With none, nothing, except that a move to a `done` category takes away all four, and that an agent moving an item
  out of `done` is refused ("give reason"). A reason on a move to `done` is refused too. `clearedBy` is the done rule
  on its own. `fieldEdits` and `expectedAfter` turn a plan into line edits and the frontmatter the write must produce.
  `Field` and `quoted` moved here from `person-ops.ts`.
- `moved_by` takes `person` (an actor of kind person, or none), `run <id>` (an agent with a run), or `agent` (an
  agent with no run). It reads `ApplyParams.actor` (`Asker` in `transitions.ts`), which the daemon fills in
  `told_who_asked`; no wire field was added. `moved_at` is the actor's `at` date, quoted. With no date it is left out.
- `packs/plan/src/frontmatter-edit.ts`: `removeFieldLine`, the one new line edit. A line in a form it does not edit
  (a block scalar) is refused with the line quoted.
- `packs/plan/src/write.ts`: the `setStatus` spec. `check` takes `reason` (`noteProblem`, the 1-200 rule of
  `reject`'s reason, now exported from `person-ops.ts`). `prepare` returns "nothing" for the status the item has (for
  every kind, before any reason rule), then builds the plan. The status line, the fields and the removals are one
  edit, under the same `expected` check.
- `packs/plan/src/person-ops.ts`: `proposalMove` takes the plan's `fields` and `drop`. Left out, `drop` is
  `clearedBy`, so `accept` and `resolve` (both to done) take the four away as well.
- `packs/plan/src/provider.ts`: `reason` (string, 1-200) is declared on the provider's `setStatus` and on the
  `setStatus` of a proposal, a spike and a question, so `task.get` lists it and the CLI mapper needs no change.
- `host/src/task_cli.rs`: one `HELP` line naming `reason`.
- Tests: `packs/plan/test/reason.test.ts` (33 tests) and, in `host/tests/task_cli.rs`, the `HELP` check added to
  the help test, `set_status_with_a_reason_writes_it_with_where_the_item_came_from_and_who_moved_it` and
  `a_reason_longer_than_200_characters_is_refused_by_the_provider_and_names_reason`.
- Four existing tests changed because they pinned the old declaration or the old agent rule: the three exact
  `setStatus` declarations (`provider.test.ts`, `questions.test.ts`, `spikes.test.ts`) now list `reason`, and the
  agent row `setStatus` on an accepted proposal to `superseded` in `transitions.test.ts` (a wall-parity table) gives a
  reason, since that move now needs one.
- Seen red at runtime. Before any code: 21 of the 33 pack tests failed (every write, every agent rule, the removal
  tests and the four declaration tests). With `movePlan` stubbed to write nothing: 15 failed (the writes, the agent
  rule, the replacement, the removal and the refusals of a form it does not edit and of a reason with done). The
  ones that pass either way test what must not change (a person's move out of done, a move with no reason, a stale
  version, the nothing case, the length refusals, which are `check`'s). In `task_cli.rs`, with `movePlan` stubbed,
  the write test failed; the length test did not, since `check` refuses it. The `HELP` check failed before the line.

### Decisions for the owner

- D1 to D3 are taken as the Notes recommend. `moved_by` and `moved_at` are written beside `reason`; all four stay
  until the item is done, a move with no reason leaves them, a move with one replaces them; every kind takes `reason`.
- A reason on a move to done is refused (alternative: take it and drop it, or keep it). Done keeps none, so a reason
  there would be lost without a word. Recommend: refuse.
- With no actor date, a reason is still written, with no `moved_at` (alternative: refuse as `accept` does). The
  daemon always sends a date; only a command that runs without it lacks one. Recommend: write.
- `accept` and `resolve` take the four away as well (alternative: only `setStatus` does). They also move an item to a
  done category, and a stale `reason` on a done item would show in the callout. Recommend: as built.
- The agent rule reads categories, not words: an agent moving an accepted proposal to `superseded` gives a reason.
  `reject`, `defer` and `accept` stay person-only and are unchanged.
- `reject`'s own `reason` is untouched: it writes `reason` and not the other three. Alternative: have it write all
  four. That is a change to a person's op, so it is left for Stage 9a's answers. Recommend: do it there.
- Plan text: none.

### Not done, by design

- The Desk's reason rule (the plan's table, "required"): no Desk before Stage 9e; its tests cover it there.
- The app's Dismiss button, the review's four answers and the callout "By <who>, <date>" (`moved_by`, `moved_at`):
  Stage 9a and the board items after this one.
- Fold's own reason ("folded into <id>"): `ts-0272-ru`, which writes through `movePlan`'s fields.
- The `reopened` view that reads `moved_from`: `ts-0277-fc`.
