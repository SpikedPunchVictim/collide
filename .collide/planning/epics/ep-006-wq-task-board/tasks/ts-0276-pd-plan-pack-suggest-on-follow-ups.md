---
id: ts-0276-pd
kind: task
status: ready
title: "Plan pack: suggest on follow-ups, keep a decision"
owners: []
links:
  - { type: blocked-by, to: ts-0275-yq }
---

## Goal

Stage 6d, 0.10 (Follow-ups and Task flow): three rules about what a run's agent files and what a person does with it.

1. A follow-up carries an optional `suggest` field: `keep`, `fold:<id>`, `carry` or `dismiss`. A run's agent writes it
   and never answers: Keep, Fold and Carry stay refused to it (Keep is the `move` op, `ts-0272-ru` is `fold`).
2. A run's agent that files a decision with `options` gets a question item, whatever the plan's `questions.keep` says,
   linked `raised-by` the run's task. The shared task names no link to it.
3. Resolving that question on a task that is shared Keeps it: it moves to the shared root, so the decision lands beside
   the task.

Today `shape_create` in `host/src/follow_ups.rs` already makes any create by a run's agent private, in the task's epic,
`raised-by` the task, with `fields.run`. Rule 2 is therefore true for the daemon already; this item holds it with a
test. `questions.keep` has no code (it is Stage 9a's), so the "whatever it says" half of the stage criterion cannot be
tested now (split, gaps).

## Success criteria

- `create` takes `suggest` (any kind). The value is `keep`, `carry`, `dismiss` or `fold:<id>` where `<id>` has the id
  shape (`ID_PATTERN`). Anything else is refused naming the four forms. Nothing checks that `<id>` exists (the person
  decides). It is stored as `suggest` in `fields`. A run's agent's `suggest` is written as sent.
- A run's agent's `create` of a question with `options` (`ts-0274-pa`) through the daemon lands in the private root,
  `raised-by` the run's task, with `fields.run`. The shared task's file has no link to it.
- `resolve` of a private question whose linked task (`raised-by` or `informs` target) is in the shared root moves the
  question to the shared root, under the same id, in the same call, by the rule of Keep: `move`'s checks apply
  (`packs/plan/src/move.ts`), including "refused when its links name a private item", naming the item. If the keep is
  refused, the resolve is not applied either, and the refusal says so. A question whose task is private, or that has
  none, is resolved where it is.
- Keep is still refused to a run's agent (`move`), and `suggest` does not change who may answer.
- `collide task create "..." kind=task suggest=fold:ts-0194-fo` works from a CLI and from a run.

## Tests

Write first:

- `packs/plan/test/follow-ups.test.ts`: `suggest` accepted for each form and refused for others, on a task and a
  question; stored in `fields`.
- `packs/plan/test/questions.test.ts` (or a new `decision-keep.test.ts`): a private question linked to a shared task is
  resolved and ends in the shared root with its `## Decision`; one linked to a private task stays; one that links a
  private item is refused, atomically.
- `host/tests/daemon_follow_ups.rs`: a run's agent files a question with options; the file is private, `raised-by` the
  task, carries `fields.run`, and the task's file is byte-identical; the agent's `move` and `fold` calls are refused;
  its `suggest` is written.
- A person's `move` of it (Keep) still works, and Keep still refuses a proposal.

## Notes

- Plan: 0.10, Follow-ups (Keep is Share of one item) and Task flow ("A decision on a task is its own question item");
  Stage 6d criteria 2 (last sentence) and 3.
- Area: `packs/plan/src/create.ts` (`checkCreate`), `person-ops.ts` (`RESOLVE`), `move.ts` (reuse its keep step, do not
  copy it), `host/src/follow_ups.rs`, `host/tests/daemon_follow_ups.rs`.
- Open in the stage, recommended (D7): the keep on resolve happens inside the provider's `resolve`, so the app, the CLI
  and the Desk all get it. The alternative is two calls from the app, which can leave a resolved private question when
  the second fails.
- Where the decision is filed from a person (`informs`, from the app) is not in Stage 6d. The `informs` rule is only
  read.
