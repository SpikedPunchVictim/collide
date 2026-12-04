---
id: ts-0261-ct
kind: task
status: ready
title: "Accept refuses a branch that moved after its review"
owners: []
links:
  - { type: blocked-by, to: ts-0258-ue }
---

## Goal

Accept merges the run's branch as it is when the person clicks Accept (`git merge --no-edit <branch>`), not the
commit the run ended at. `ts-0258-ue` leaves the branches Collide makes for runs (`collide/run-*`) out of its findings,
so another run's agent, whose sandbox can write the main checkout's `refs`, could move this run's branch after its
review, and Accept would merge commits nobody reviewed. Only the clean-worktree check stands in the way today, and an
agent that can write the git folder can make that pass. Found in `ts-0258-ue`'s review; the owner chose (2026-12-04)
that Accept refuses a branch that moved after the run ended.

## Success criteria

- Accept reads the run's branch and compares it with the end head Collide recorded for the run's phase (the commit
  after Collide's own commit of the leftovers, `finish_quick`). When they differ, the accept is refused before the
  merge check, nothing is merged, the `Review` item is put back as for any refusal, and the message says what
  happened in plain words: the branch moved after the run ended, from which commit to which, so check it, then
  re-prompt or discard. The ids are short (7 characters) in the message.
- A run with no recorded end head (from before end heads were kept, or one that could not be read) is refused the
  same way, with its own sentence: Collide cannot tell what was reviewed.
- A branch at its end head merges exactly as today. A re-prompt's run has its own end head, so accepting it after a
  re-prompt works.
- The person's own commit on the run's branch after its end is refused too. That is the rule as chosen: the message
  names re-prompt as the way to carry a change of the person's into the run.
- The check uses Collide's own git, pinned to the repository's git folder as `ts-0258-ue`'s read is, never the run
  worktree's `.git` file, which the agent can repoint.
- `recover_accepts` is unchanged: a merge an earlier daemon made is finished as today.

## Tests

Write these first, in `host/tests/adapters/claude/accept.rs`, with the existing `reviewed` helpers:

- a branch moved after the review (`git update-ref refs/heads/collide/<run> <other commit>`) is refused; the base is
  unchanged, the item is back in the Queue, the worktree is still there, and the message names both short ids;
- a branch at its end head merges (the existing merge tests stay green);
- a run whose end head is missing from the store is refused with the "cannot tell" sentence;
- accept after a re-prompt merges.

## Notes

- `host/src/file_run/accept.rs` (`try_accept`, `check_merge`, `Refs`); the end head: `FileRuns::record_head` with
  `Head::End`, `Store::set_phase_end_head`, `RunStore` `phase_heads`; the pinned git: `Git::acting_on` and
  `BuiltinWorkspace::read_refs` in `host/src/workspace.rs` and `host/src/ref_watch.rs`.
- `run.diff` reads the branch's head live (`host/src/run_diff.rs`); it is not changed here.
