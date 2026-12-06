---
id: ts-0275-yq
kind: task
status: ready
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
