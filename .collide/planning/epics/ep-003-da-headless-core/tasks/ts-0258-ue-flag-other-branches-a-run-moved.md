---
id: ts-0258-ue
kind: task
status: done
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

### Built

Backend only. The sentence on the review card is not built (see Not done).

- `core/src/owner/run.rs`: `RefFinding`, tagged by `change`: `moved` (`name`, `before`, `after`, `checked_out`),
  `created` (`name`, `after`, `checked_out`), `deleted` (`name`, `before`, `checked_out`), `more` (`count`) and
  `not_checked` (`reason`). `RunRecordResult.ref_findings`, sorted by ref name, absent when empty and for a run from
  before it was kept. `name` is the full ref (`refs/heads/main`); the ids are full. The card's "was at `3f2a91c` ...
  is at `8d04e7b`" is the first seven characters of `before` and `after`.
- `host/src/ref_watch.rs` (new): `RefsRead` (`read` with `name → id`, or `unchecked` with a reason; it is what the run
  keeps from launch), `RefLimits`/`LIMITS` (10,000 refs, 5 s), `compare` (pure: before, after, the run's own branch,
  and a lazy read of the checked-out branches), `decision_rule`, and two methods on `Git`: `read_refs` (`git
  for-each-ref --count=<limit + 1>` under `run_bounded`) and `checked_out_branches` (`git worktree list --porcelain
  -z`, bounded the same way).
- `host/src/workspace.rs`: `BuiltinWorkspace::read_refs` and `checked_out_branches`, through `repository_git`: the
  hardened runner (`Git::acting_on`, so `PROGRAM_KEYS` and `core.hooksPath` apply) pinned with `--git-dir` to the
  repository's git folder, which is the parent of the `worktrees` folder of the recorded worktree folder
  (`sandbox_plan::split_worktree_git_dir`, now `pub(crate)`). The worktree's `.git` file is never read; the agent can
  repoint it. `Git::command` is `pub(crate)`.
- `host/src/file_run/ref_check.rs` (new) and `host/src/file_run.rs`: `RunContext.refs_at_launch` and `.ref_findings`
  (both `#[serde(default)]`). `launch` reads the refs just before `start_attempt` (after the cache wait, so the
  person's commits during a clone are not counted; kept if a start is tried again). `on_phase_end` calls
  `check_other_refs` first, whatever way the phase ended, so the finding is on the record before the run shows as
  final and before the Review item. `check_other_refs` takes the launch state out of the context (one comparison;
  the stored context does not keep every ref), compares, keeps the findings and writes one `guard.decision` each:
  layer `harness`, verdict `deny`, scope `run`, actor workflow, phase `build`, empty `tool_call_id`.
  `FileRuns::ref_findings_of` feeds `run.record` (`host/src/daemon.rs`).
- **A restart between start and end.** The launch read is in `RunContext`, which `sync` stores after the start and
  `FileRuns::new` reads back, so the end compares against the launch state. A re-prompt is a new run and a new launch
  read of its own. A run from before this item has no launch read and is not compared.
- Generated: `pnpm gen` ran; `schemas/RunRecordResult.*.json` and `packages/pack-sdk/src/generated/RunRecordResult.*`
  are in step. No app source changed; the app typechecks and builds.
- Tests, `host/tests/ref_watch.rs` (20, real `git`, cleared environment, temp `HOME`): own branch only and no change
  give no finding; a branch of another run (`collide/run-*`) is left out; `main` moved gives `moved` with both ids and
  `checked_out: true`; a branch nobody has checked out says `false`; one checked out in another worktree says
  `true`; created and deleted branches; a tag moved, created and deleted; name order; more than `MAX_LISTED` changes
  end in `more`; the limit is exact (2 refs read at limit 2, cut at limit 1); 300 refs at limit 100 are cut and the
  finding says `not checked ... at launch`; a zero time is cut (`did not end within`) and says `at the end`; 3,000
  refs read under the default limit; a `.git` file repointed at a decoy repository does not change the read; the
  checked-out set is every worktree's branch and no tag; the rule names (including `/`, quotes, `$`, non-ASCII and a
  200-character name, all passing `is_rule_name`).
  `host/tests/adapters/claude/ref_findings.rs` (7, over fake Claude): `main` moved gives the finding on the record,
  a harness deny decision with rule `moved branch main`, and Accept still offered; the finding is there when the run
  shows final; own branch only gives no finding, no decision and no key on the wire; a created branch and tag; a
  stopped run; the launch state across a daemon restart (main is moved before the restart, so a read taken again
  after it would find nothing); a task-file run.
- Seen red at runtime before the code (`read_refs` and `compare` stubbed to return an empty read and no findings,
  `decision_rule` an empty string, `ref_findings_of` empty): 17 of the 20 in `ref_watch.rs` failed on their
  assertions. The three that passed on the stub expect no finding (own branch only, nothing changed, another run's
  branch). 6 of the 7 host tests failed on the missing finding; the seventh (own branch only) expects none and passed.
  A test that the read runs no program from the repository's config was written and dropped: `for-each-ref` and
  `worktree list` run none, so it could not fail. The hardening is that the call goes through `Git::acting_on`, as
  `ts-0250-rw`'s do.

### Decisions for the owner

- **The bound: 10,000 refs and 5 s.** Count: a repository has dozens to a few thousand branches and tags, and 10,000
  refs is about 1 MB in the stored context. Time: the test reads 3,000 refs in well under 5 s on a loaded machine (I
  did not time 10,000); 5 s holds the end of a run no longer. At either limit, or when git fails, the
  run gets one `not_checked` finding that says why and at which read (launch or end). Alternative: no count limit and a
  time limit alone (a larger context). Recommend the two.
- **How the rule names the ref.** `is_rule_name` refuses `/` and caps at 64, so the rule is what changed, the kind and
  the short name with other characters made `_`: `moved branch main`, `created tag v1.0`, `moved branch feature_x`;
  `more refs changed` and `refs not checked` for the two without a ref. The exact name is on the run's `ref_findings`.
  Alternative: allow `/` in `is_rule_name`, which the note on it says keeps a command from passing as a rule. Recommend
  keeping it strict. The item says "the ref name as the rule"; this is the closest a rule may be.
- **`collide/run-*` branches are left out.** Runs go side by side and commit on their own branches, so without this
  every run would flag every other. The cost: an agent that moves another run's branch is not found. Alternative:
  leave out only the branches of runs that were live during this one; needs the run table at the end. Recommend a later
  item if parallel runs matter.
- **Who moved a ref is not known.** A person who commits in the main checkout during a run is flagged too. The card's
  "Check before you accept" fits. Alternative: read the branch's reflog for entries by Collide's agent; the agent can
  write `logs`, so it proves nothing. Recommend leaving it.
- **`checked_out` is `true` when it cannot be read**, so a doubt never reads as safe. It is read only when a branch
  changed (no extra call otherwise).
- **At most 100 findings are listed**, then `more` with a count. A run that made 10,000 tags would otherwise put 10,000
  events in the log and a very long record.
- **Decisions have an empty `tool_call_id`**, as a revoke's does; they belong to no tool call.
- **Plan text.** Stage 3e, "The snapshot's sandbox settings": add that a run's end compares the main checkout's branches
  and tags with their state at launch (bounded: 10,000 refs, 5 s; cut means "not checked"), that a changed ref other
  than the run's own branch and `collide/run-*` is a `guard.decision` of layer `harness`, and that the run record
  carries it as `ref_findings`.

### Not done, by design

- The sentence on the review card, the flag on Accept and the app unit for the sentence (`app/src/loop/RunCard.tsx`):
  the owner is reviewing the layout in the mock (note 77) first. The record carries what the sentence needs.
- `collide run` does not print the findings; the card is where a person sees them.
- A person's own commits in the main checkout during a run are indistinguishable from the run's.

### Review (coordinating agent, 2026-12-04)

- **Fixed: another run's accept flagged every run still working.** An accept merges into the base branch, so `main`
  moved under each other run of the repository, and each was flagged for "moved branch main" at its end: a false
  flag in the normal flow of parallel runs. Now the accept carries its own move into the launch state of each other
  live run of the same repository (`ref_watch::carry_own_move`, `FileRuns::carry_own_move`). A run whose launch state
  has the branch where the accept found it gets the merged commit; one that has it elsewhere (the run or the person
  moved it first) keeps its launch state and is still flagged. The context is stored again, so a restart keeps the
  carry. A kill between the merge and the carry leaves it uncarried: a false flag, never a missed one.
- **Lock order.** The carry locks the other runs one at a time while it holds the merge lock, so the accept now takes
  the merge lock before its own run's. Nothing else takes the merge lock.
- **Tests.** `ref_findings::another_runs_accept_that_moves_main_while_a_run_works_is_not_that_runs_finding` (two runs
  on one board, one accepted while the other waits). With the carry taken out it fails with the false
  `Moved { refs/heads/main }`. Three unit tests in `host/tests/ref_watch.rs` hold the carry's rules.
- **The card's sentence** (mock note 77) no longer says the run moved the branch: "Branch `main` moved while this run
  worked, and Collide did not move it. ... If you did not move it either, the run did. Check before you accept."
  The person's own commits during a run still show; Collide cannot tell them apart.
- **The app unit** is the Queue's review item (`app/src/loop/Queue.tsx`, `ReviewItem`), not `RunCard.tsx`. It is a
  follow-up once the owner approves note 77.
- **Seen, not changed (outside this item).** Accept merges the run branch's tip, not the end head the review showed.
  Another run's agent can move a `collide/run-*` branch, which this item leaves out of findings; the accept's
  clean-worktree check is what stands between that and a merge of unreviewed commits.
