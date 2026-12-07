---
id: ts-0272-ru
kind: task
status: done
title: "Plan pack: fold an item into another"
owners: []
links:
  - { type: blocked-by, to: ts-0271-pd }
---

## Goal

Stage 6d, 0.10 (Task flow, "Found work has four answers"): the plan pack's `fold { into }` op. It appends one dated line
to the target task's `## Success criteria` naming the source, links the source `folded-into` the target, and sets the
source `dropped` with the reason "folded into <id>". A run's agent is refused. The two wall layers that `move` has
(Keep) are the model: `moveWall` in `packs/plan/src/move.ts` and the daemon's refusal in `judge_write`
(`host/src/daemon.rs`).

The review's answer buttons (Fold into…, Carry) and the `carries` link a fold from a run's review adds are Stage 9a's.
`fold` takes only `into`.

## Success criteria

- `fold { into: <task id> }` on a task (`ts-0271-pd` has the link type):
  - appends one line to the target's `## Success criteria`, dated with the actor's `at` date and naming the source's id
    and title, for example `- (folded in 2026-12-06) ts-0194-fo: <title>`. Open in the stage: the line's exact words;
    this item takes that form and keeps it in one constant;
  - writes `folded-into: <target>` on the source and sets it `dropped`, with `reason: folded into <target id>` and
    `moved_from` (`ts-0270-ds`'s fields; the same write);
  - writes both files or neither, under both items' locks in a fixed order (the order `move` and `reid` take).
- A target with no `## Success criteria` heading gets the heading and the line. A target that is done, dropped or not a
  task is refused naming why. A source that is not a task, is already dropped, already folded, or is its own target is
  refused. The `expected` check of each file holds (a changed target is a stale write).
- A fold into a task with a live fake run changes nothing in the run: no event the run reads, no checkout touched. The
  target's own file is the only place the line lands (it shows in the run's review as added after the run started; that
  display is Stage 9a's).
- `task.get` on the target names the incoming link "absorbed" (`ts-0271-pd`).
- A run's agent is refused by the daemon (`code::NOT_PERMITTED`, naming the run, the op and the item, as `move`'s
  refusal does) and, as the second wall, by the provider when `actor.kind` is `agent`. The app and the CLI from a
  terminal apply it with no confirmation (it is no `PersonOnlyOp`).
- `collide task <id> fold into=<target>` works; `HELP` in `host/src/task_cli.rs` and the guide's person-only text in
  `host/src/guide.rs` are checked: `fold` is no person-only op, but a run's agent is told it is refused. Add `fold` to
  the refusal sentence of the guide, and keep the guide's tests green.

## Tests

Write first:

- `packs/plan/test/fold.test.ts` (new; style of `feature-ops.test.ts`): the two files' contents after a fold; the target
  without the heading; each refusal; a crash between the two writes is not left half done (use the lock-churn helpers if
  the pack has a way to fail the second write); the agent wall.
- `host/tests/daemon_follow_ups.rs` or a new test beside it: a run's agent that calls `fold` through the daemon is
  refused with the run id and nothing is written; the app's caller applies it.
- A fake live run on the target: its checkout, events and record are unchanged after the fold.
- `host/tests/task_cli.rs`: the CLI form parses and the `HELP` names `fold`.

## Notes

- Plan: 0.10, Task flow, first bullet and the table ("Keep, Fold into…, Carry, Dismiss": a run's agent refused, it may
  `suggest`). Criteria 1 and 2 of Stage 6d.
- Area: `packs/plan/src/` (a new `fold.ts` beside `move.ts`; `provider.ts` `OPS` declares it with its argument schema;
  `write.ts` dispatches), `host/src/daemon.rs` (`judge_write`: add `fold` beside `move`), `host/src/guide.rs`.
- Gap in the stage (split-6d, contradictions): the table says the Desk may fold. The provider is told `agent` for a
  run's agent and for a workflow alike, so its second wall cannot tell them apart until Stage 9e. The daemon's wall can
  (`Caller::RunAgent`); the provider's refuses any `agent`, as `moveWall` does.
- Do not write the `carries` link here. The review (Stage 9a) calls `link` as a second op.

### Built

- `packs/plan/src/fold.ts` (new): `FOLD`; `FOLD_LINE(date, id, title)`, the one constant for the line's words,
  `- (folded in <date>) <id>: <title>` (the review, Stage 9a, names the line from it); `checkFold` (`into` is a task
  id, no other argument); `foldWall` (the provider's wall, any `agent` actor, in `moveWall`'s words); `withSuccessLine`
  (appends under `## Success criteria` after the last line of the section and before the next heading, makes the
  heading at the end of the body when it is missing, keeps the file's own line ending, and leaves a section that
  already has a line for the same source alone); `foldLocked` (the write).
- `foldLocked` works out both files before it writes either, so a refusal writes nothing. It writes the target, then
  the source (`failpoint('between-files')` sits between them, as in `renameSectionLocked`). A source write that fails
  puts the target back as it was. A kill between the two leaves each file whole, with the line in the target and the
  source not yet dropped; the same fold sent again finds the line and writes only the source.
- Reused, not copied: the source's drop and its four fields come from `movePlan`, `fieldEdits` and `expectedAfter`
  (`move-fields.ts`); the link's rules from `taskLinkRefusal`, which moved from `write.ts` to the new `task-links.ts`
  so that both ops share it (its text is unchanged); the link edit from `addLinkLine`; the status edit from
  `setStatusLine`; the two-file write and `failpoint` from `rename-section.ts` and `atomic.ts`; the locks from the
  `reid` path in `applyOp` (every root that exists, the shared one first). `move-fields.ts` gains `dayOf`, which
  `movePlan` now uses for `moved_at`, so a fold and a move read the actor's day in one place.
- What it refuses, beyond `taskLinkRefusal` (no feature target, a source that is not a task, itself, no such task, a
  target that is not a task, a source folded into another task): a source already folded into this target, a source
  already dropped, a target that is done or dropped (naming which), a shared source and a private target (the source
  would name a private item; keep the target first), a day that is not known (no valid `actor.at`), and a target body
  that would pass `BODY_CAP`. A stale source version is a `conflict`; a target that changed since the scan is refused
  as changed while read.
- `packs/plan/src/write.ts`: `fold` is in `OP_NAMES`; `applyOp` checks the wall right after the id (before the
  version), checks the arguments, takes the locks as `reid` does, and dispatches to `foldLocked`.
  `packs/plan/src/provider.ts`: `OPS` declares `fold` with `into` (pattern `ID_PATTERN`), required, no other key.
- `host/src/daemon.rs` `judge_write`: the run-agent refusal that `move` had now covers `fold` too, in the same words
  ("run <run> may not fold <id>: only a person does that, in the app or the CLI") with data `{run, op, item}`.
  `fold` is no `PersonOnlyOp`: the app and the CLI apply it with no confirmation.
- `host/src/guide.rs`: the sentence on refusals now says `collide run` and `collide task <id> fold` are refused to a
  run's agent. `host/src/task_cli.rs` `HELP`: a paragraph for `fold` beside the one for `setStatus`'s `reason`.
- `pnpm gen` output is unchanged: `fold` rides `initialize`, not the wire schema.
- Tests: `packs/plan/test/fold.test.ts` (40: both files after a fold, the line's place with and without the heading,
  an empty section, a last section, a second fold, CRLF, a title with a quote and a colon, every source status, stale
  version, no version, no day, every refusal, the kill between the two writes and the same fold again, a source that
  cannot be written and the target put back, both walls, the private root). `host/tests/daemon_follow_ups.rs`:
  `fold_is_refused_to_a_runs_agent_naming_the_run_the_op_and_the_item_and_writes_nothing`,
  `fold_from_the_cli_is_applied_with_no_confirmation`, `fold_from_the_app_is_applied_with_no_confirmation` (the
  tree can now read this test's process as the app), and
  `a_fold_into_the_task_of_a_live_run_changes_nothing_in_the_run` (a run recorded on the target with a live phase in a
  checkout of its own: its record, its state and its checkout are as they were, and every event the fold adds is a
  task change by the person). `host/tests/task_cli.rs`: `help_names_fold_and_says_who_may_make_it`,
  `fold_from_a_terminal_writes_both_items_with_no_confirmation_and_the_target_names_the_source_absorbed` (the
  CLI form, and `task.get` on the target says "absorbed") and
  `fold_into_a_task_that_is_done_is_refused_by_the_provider_and_writes_nothing`. `host/src/guide.rs`:
  `the_guide_tells_a_runs_agent_that_run_and_fold_are_refused_to_it_and_fold_is_no_person_only_op`.
- Two tests that list the pack's ops follow the new list: `write.test.ts` (the ops, each with an argument schema) and
  `feature-ops.test.ts` (`renameSection` is a source op); `fold` sits after `move`.
- Seen red at runtime. With `fold.ts` holding only `FOLD_LINE` and nothing wired, 39 of the 40 tests in
  `fold.test.ts` failed (`unknown op "fold"`; the one that passed is the `FOLD_LINE` test). With the daemon change not
  yet made, `fold_is_refused_to_a_runs_agent_...` failed because the provider's wall answered, not the daemon's. With
  the guide and `HELP` text at HEAD, `the_guide_tells_a_runs_agent_...` and `help_names_fold_and_says_who_may_make_it`
  failed. With the idempotence check and the put-back removed from `foldLocked`, both tests of
  "both files or neither" failed. The three Rust tests that apply a fold, and the two CLI ones, were written against
  the finished pack; they need the pack's `fold` and were not run against a pack without it.

### Decisions for the owner

- The line is `- (folded in <date>) <id>: <title>`, as the item's example. Alternative: link the id as markdown or
  add the source's reason. Recommend: as built; one constant, so a change is one line.
- The target is written first, then the source. A kill between them leaves the line and a source not yet dropped,
  and the same fold finishes it. The other order would leave a dropped source with no line, which nothing repairs.
  Recommend: as built.
- A fold emits a `task.changed` event for the target as well as for the source (as `reid` does for each file it
  writes), with the target's status unchanged. No run event is added. Alternative: name only the source. Recommend:
  as built; the app and the corpus learn of the target's new line from the write, not only from the watcher.
- A done source is refused (coordinator, 2026-12-06, on the builder's recommendation): done work is carried, not
  folded. Alternative: fold it, moving it from `done` to `dropped`.
- A shared task cannot be folded into a private one. Alternative: allow it. Recommend: refuse (a shared item must not
  name a private one, the rule `move` has).
- A fold with no `actor.at` is refused, as `accept` is, because the line and `moved_at` need the day. Everything the
  daemon sends has it.
- Plan text: none needed.

### Not done, by design

- The review's answer buttons (Fold into…, Carry) and the `carries` link a fold from a run's review adds: Stage 9a.
- The review's display of the line as added after the run started: Stage 9a.
- Telling a run's agent from a workflow in the provider's wall: Stage 9e. The provider refuses any `agent`.
- The derived `open_carries` and `superseded_by`: `ts-0273-ng`.
