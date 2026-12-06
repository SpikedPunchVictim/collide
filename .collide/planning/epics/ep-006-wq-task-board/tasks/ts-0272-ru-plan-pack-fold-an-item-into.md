---
id: ts-0272-ru
kind: task
status: ready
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
