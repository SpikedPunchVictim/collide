---
id: ts-0276-pd
kind: task
status: done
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

### Built

- `packs/plan/src/item.ts`: `SUGGEST_PATTERN` and `suggestProblem` (the four forms; `fold:<id>` takes the id shape;
  nothing checks that the id exists). `create.ts`: `checkCreate` takes `suggest` for any kind; `fileOf` writes
  `suggest: "<value>"` after `recommended`, so it lands in `fields`. `provider.ts`: the `create` args schema declares
  `suggest` with `SUGGEST_PATTERN`. A run's agent's value is written as sent (`shape_create` forces only the root,
  `run`, `raisedBy` and the epic).
- `packs/plan/src/write-content.ts` (new): `contentOf`, the part of `writeLocked` that works out an op's whole new file
  (second wall, version check, edit, body) without writing. `writeLocked` in `write.ts` now calls it, then writes.
- `packs/plan/src/move.ts`: `moveLocked` takes an optional `resolved` buffer. Every Keep check runs first, unchanged.
  With `resolved` the file is written at the new place with `replaceFile`, read back against the resolved bytes,
  `failpoint('between-files')` runs, and the private file is removed. The reply carries the resolved item and its
  `open` to `resolved` transition. Without it, a plain Keep behaves as before.
- `packs/plan/src/resolve-keep.ts` (new): `resolveKeeps` (a private question with a `raised-by` or `informs` link to an
  item in the shared root) and `resolveKeepLocked` (resolve text from `contentOf`, then `moveLocked` with it). A refused
  keep answers `<id> was not resolved, because it cannot be kept: <move's words>`. `applyOp` in `write.ts` locks both
  roots, shared first, for that case only.
- Kill between the two writes: the shared copy is the resolved question, the private copy is the open one, no temp file
  stays. Sending the same resolve again (same version, same day) finds the shared file equal to the bytes this resolve
  writes and only removes the private file, answering ok with the same files and transition.
- `host/src/task_cli.rs` help and `host/src/guide.rs` text name `suggest`, its four forms, and a decision's options.
- Tests, by name: `packs/plan/test/follow-ups.test.ts` (`a create with suggest`: each form for a task and a question,
  ten bad values, `fold:` to nowhere, schema declared, an agent still cannot keep or resolve);
  `packs/plan/test/decision-keep.test.ts` (16: keeps in the same call, via `informs`, `text` and `by`; resolves in place
  with no task, a private task, a `raised-by` naming no item, an already shared question; refused atomically for a
  private link, an id on another branch, an epic with no shared folder, an id in both roots, a stale version, an agent,
  no `actor.at`; the kill test); `host/tests/daemon_follow_ups.rs` (eight new, listed in the file under "a run's
  agent's decision, and suggest"; `collide_task_create_in_a_run_files_the_item_as_the_runs_agent` now shares
  `create_as_a_runs_process`); `host/tests/task_cli.rs`
  `help_names_suggest_with_its_four_forms_and_says_it_answers_nothing`;
  `host/src/guide.rs` `the_guide_names_suggest_with_its_four_forms_and_a_decisions_options`.
- Seen red at runtime before the code: 18 of the new `follow-ups.test.ts` tests, 9 of `decision-keep.test.ts`
  (resolved in place, or the kill never
  happened), 9 of the 27 in `daemon_follow_ups.rs`. With `resolveKeeps` stubbed to the old
  behaviour (false) the same 9 `decision-keep.test.ts` tests fail again, and so does
  `a_person_resolving_the_agents_question_in_the_app_keeps_it_beside_the_task_in_the_same_call`.
  The help and guide tests were written with the text and not seen red. Tests that hold today's behaviour (agent's
  question private and `raised-by`, task file untouched, Keep refused to an
  agent, Keep refuses a proposal) pass before and after, as the item asks.
- No wire type changed, so `pnpm gen` output did not change. `host/src/follow_ups.rs` did not change.

### Decisions for the owner

- The re-send after a kill compares bytes. The resolved text holds `human:<date>`, so a re-send on a later day is
  refused as "in both roots" and the person gives the private copy a new id or removes it by hand. Alternative: compare
  everything but the date. Recommend: as built; the case is a kill plus a day change.
- `suggest` is allowed on any kind and either root, not only on follow-ups a run files. Recommend: as built; the
  briefs (`ts-0285-jp`) say who writes it.
- The keep reuses `moveLocked` with the resolved bytes rather than a second copy of its checks, so a later change to
  Keep's rules applies to resolve too. Alternative: resolve in place, then call `move`: it can leave a resolved private
  question when the keep is refused (D7). Recommend: as built.
- A question whose `raised-by` or `informs` target is shared but is not a task (an epic, a spike) also keeps.
  Alternative: tasks only. Recommend: as built; the rule reads the link, and the link names an item.
- Plan text: none needed.

### Not done, by design

- `questions.keep` (plan setting): no code before Stage 9a, so "whatever `questions.keep` says" has no test.
- Filing the decision with an `informs` link from the app: not in Stage 6d.
- The drawer's decisions list, which reads the kept question: `ts-0282-ba`. The briefs that tell a build's agent to file
  `suggest=<answer>` and questions with options: `ts-0285-jp`.
- Showing `suggest` in the app: a later Stage 6d item; no app change here.
