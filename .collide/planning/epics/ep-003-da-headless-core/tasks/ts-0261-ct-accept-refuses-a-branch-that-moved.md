---
id: ts-0261-ct
kind: task
status: done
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

### Built

- `host/src/file_run/accept.rs`: `FileRuns::check_branch_unmoved`, called in `try_accept` after the two locks and
  before `check_merge`, so a refused accept writes no `step.intent`. It reads the run's `PHASE_NAME` row of
  `Store::phase_heads` and compares its `end_head` with the branch. Three refusals, each ending "Nothing was merged":
  the branch moved (both ids short, 7 characters; says to check it, then re-prompt or discard, and that a change of
  the person's goes into the run by re-prompt); no end head kept (the "cannot tell" sentence); the store or git could
  not be read (names the error). `short` makes the 7-character ids. Module notes list it as step 0.
- `host/src/workspace.rs`: `BuiltinWorkspace::pinned_branch_head`. It runs `git rev-parse --verify
  refs/heads/<branch>^{commit}` with the runner `repository_git` gives (`Git::acting_on` the repository's own git
  folder, as `read_refs` does). I did not use `branch_head`: it runs the plain runner in the repository path. I did
  not use `tree_git`: it is pinned to the worktree's git folder, and the agent writes there. A missing branch is an
  error here, so it is refused, never read as "no change".
- `recover_accepts` and `run.diff` are unchanged. No wire change, no generated file.
- Tests in `host/tests/adapters/claude/accept.rs`, with a `Reviewed::end_head` helper:
  `a_branch_moved_after_the_run_ended_is_refused_and_names_both_commits` (red at runtime: gave `Merged`),
  `a_commit_of_the_persons_own_on_the_branch_after_the_end_is_refused` (red at runtime: gave `Merged`),
  `a_run_with_no_recorded_end_head_is_refused_because_collide_cannot_tell_what_was_reviewed` (red at runtime: gave
  `Merged`; the row is deleted with the daemon stopped, then the daemon restarts), `a_branch_at_its_end_head_merges_it`
  and `accept_after_a_reprompt_merges_the_commits_of_both_phases` (green before and after; they guard the new check).
  I saw the red runs against the code before the change, with the three new tests compiled in.

### Decisions for the owner

- **A branch that cannot be read is a refusal**, with git's words, not a skipped check. Alternative: merge anyway.
  Recommend the refusal: the check is a safety gate.
- **The person's own commit after the end is refused**, as chosen. The message points to re-prompt. The review item
  stays, so a refused person is never stuck: discard and re-prompt both work.
- **Plan text.** Stage 3e, accept: add that Accept refuses when the run's branch is not at the end head Collide kept
  for the run's phase (or none was kept), read with Collide's own git pinned to the repository's git folder.

### Not done, by design

- A re-prompt taken after the branch moved is not checked: the new phase starts from the branch as it is. Whether a
  re-prompt should refuse a moved branch too is open; nothing in this item does it.
- The review card does not say the branch moved before Accept is clicked: the refusal message is the only place.
