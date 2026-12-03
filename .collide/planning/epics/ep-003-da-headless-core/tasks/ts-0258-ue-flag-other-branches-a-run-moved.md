---
id: ts-0258-ue
kind: task
status: ready
title: "Flag other branches a run moved (if needed)"
owners: []
links:
  - { type: blocked-by, to: ts-0257-gs }
  - { type: blocked-by, to: ts-0256-jw }
---

## Goal

Built: `ts-0243-zv` found that Claude's sandbox cannot narrow writes to the run's own ref and reflog (open question
36). A linked-worktree commit writes `refs` and `logs` in the main checkout, so a contained agent can move the
person's other branches. Measured: for a linked worktree Claude allows writes to the main checkout's `.git` on its
own, and with `allowWrite` naming only the run's ref and reflog the agent's Bash still wrote under `refs/tags`; a
`denyWrite` for the other refs broke the run's own commit, which needs a lock file beside its ref. So `refs`, `logs`
and `packed-refs` stay whole in `ts-0249-zx`'s write list. The fallback the plan names has two parts: the hook denies
the ref movers, and the run's end compares the main checkout's refs with their state at launch and flags any other
branch moved, in review. The first part is already in `ts-0244-wb` (`git update-ref`, `git branch -f` and `-D`,
`git filter-branch`). This item builds the second.

## Success criteria

- At a run's launch, Collide records the refs of the main checkout (name and object id, for branches and tags), as
  a value on the run's record, read with Collide's own git call (the hardened one of `ts-0250-rw`).
- At the run's end (finished, stopped or failed), it reads the refs again and compares. Any ref other than the run's own
  branch whose id changed, or that was created or deleted, is a finding on the run: the ref's name, what changed
  and whether the change moved a branch the person has checked out anywhere.
- The finding shows on the run's review card as a plain sentence ("This run moved branch `main`, which it should not
  have. Check before you accept."), and keeps accept available but flagged, as a protected-file flag does (0.9).
- A run that moved nothing else shows no finding and costs no extra call beyond the two reads.
- The refs are read with a bounded call: a repository with very many refs does not stall the end of a run. The limit
  and what happens at it (the finding says "not checked") are an item decision.
- The finding is recorded as a `GuardDecision` (`ts-0252-zh`), layer `harness`, verdict deny, with the ref name as the
  rule, so the record has it beside the others.

## Tests

Write these first, with real `git` in temp repos and a cleared environment:

- A run whose worktree commit moves only its own branch: no finding.
- A run that also moved `main` (the test moves it directly, as the sandbox would let a contained agent do): a finding
  naming `main`.
- A created and a deleted branch each give a finding.
- A tag moved gives a finding.
- A repository with many refs: the bounded read returns within the limit and the finding says "not checked" when
  cut.
- Host, over fake Claude: a prompt run whose fake moves a ref outside its branch ends with the finding on the run
  record and on the review card (app unit for the card's sentence).

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The snapshot's sandbox settings" (the `refs` and `logs` clause); open question 36;
  0.9 (protected files are flagged in review).
- The stage has no success criterion for this fallback (a gap in the stage's text); the criteria here are the
  split's (2026-12-02).
- The comparison reads Collide's own view of the repository, never the agent's.
- Area: `host` (`file_run.rs` or `file_run/quick_run.rs` at the run's start and end; `workspace.rs`), `core` (the
  record field), `app/src/loop/RunCard.tsx` for the sentence.
