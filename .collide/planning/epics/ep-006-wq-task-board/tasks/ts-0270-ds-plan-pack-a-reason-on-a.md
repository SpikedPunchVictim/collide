---
id: ts-0270-ds
kind: task
status: ready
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
