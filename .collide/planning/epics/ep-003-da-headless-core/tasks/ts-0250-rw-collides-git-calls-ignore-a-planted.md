---
id: ts-0250-rw
kind: task
status: done
title: "Collide's git calls ignore a planted worktree config"
owners: []
links:
  - { type: blocked-by, to: ts-0249-zx }
---

## Goal

Collide's own git calls in a run's worktree do not run a program the agent planted. The sandbox lets the agent write
its worktree. Its Bash cannot write the `.git` file there, which `ts-0249-zx` denies (`ts-0243-zv`, measured), but
Claude's Edit and Write tools run outside the sandbox (Stage 3e, "Collide's own git calls"). A `.git` file that
points at a config with `core.fsmonitor`, `core.hooksPath` or `diff.external` set would make Collide's next
`git status`, diff or accept run the agent's program, outside the sandbox, as the person.
This item closes that for every git call Collide makes in a worktree.

The fix, as the stage states it (inferred; design review): each call passes the git folder explicitly and overrides
the config keys that run programs, so a planted file is not read.

## Success criteria

- Every git call of Collide's whose working directory is a run's worktree takes the worktree's git folder from
  Collide's own record of the workspace (not from the `.git` file in the worktree), passes it as `--git-dir` (and
  the worktree as `--work-tree`), and passes `-c` overrides that turn off every key that runs a program. The keys:
  `core.fsmonitor`, `core.hooksPath`, `core.sshCommand`, `core.pager`, `core.editor`, `diff.external`,
  `gpg.program` and `credential.helper`. The builder confirms the list against
  git's documentation for the installed version and records the version; a key that git runs as a program and that
  is missing from the list is a defect of this item. Filters (`filter.*.clean` and `.smudge`) and `textconv` are
  dealt with as the builder finds git able (a `--no-textconv` and `--no-ext-diff` are already on the diff:
  `host/src/run_diff.rs`).
- The calls are in one place. `Git` in `host/src/workspace.rs` (`command`, `run`, `run_with_input`, `text`,
  `merge_check`) is the shared runner for the prompt run, accept, discard and the run diff; the other callers that run
  in a worktree (`host/src/commit.rs`, `host/src/checkout.rs`, `host/src/git_objects.rs`, `host/src/task_changes.rs`,
  `host/src/run_cli.rs`, `host/src/boards.rs`) are listed by the builder, each marked as in a run's worktree or not,
  and each one that is gets the same treatment through the same function. A caller that is not in a worktree (the
  board's own repository, a fetch) is not changed, and the builder says why.
- The worktree's git folder is the one Collide recorded when it made the worktree (`BuiltinWorkspace::provision`).
  If the record and the `.git` file disagree, the call uses the record and the run notes the mismatch in its log.
- A test repoints the worktree's `.git` file at a config with `core.fsmonitor` set to a script that writes a marker,
  and Collide's call (status, diff, branch-head, the accept path) does not run it: the marker file does not exist.
- The same test for `core.hooksPath` (a `pre-commit` or `post-checkout` that writes a marker, on a commit or
  checkout Collide makes) and `diff.external` (on the run's diff).
- No behaviour change for a normal worktree: the existing prompt-run, accept, discard and diff tests pass unchanged.

## Tests

Write these first, in `host/tests/` beside the workspace and prompt-run tests, with real `git` in temp repos (the
`env_clear` pattern of `host/src/git_objects.rs` and `task_changes.rs`'s test helper: a cleared environment and a
temporary home):

- Repointed `.git` file with `core.fsmonitor`: the marker is absent after each call Collide makes in that worktree.
- Repointed config with `core.hooksPath`: the hook marker is absent after Collide's commit or checkout.
- A config with `diff.external`: the run's diff does not run it and still returns the patch.
- Normal worktree: the same calls return what they returned before the change (reuse the existing assertions).
- A mismatch between the recorded git folder and the `.git` file: the recorded one is used.
- A unit test of the override list: each key is present in the argument vector the function builds.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "Collide's own git calls" and the criterion on a repointed `.git` file; 0.2.
- Inferred, not measured: that an explicit `--git-dir` and these `-c` overrides keep git from reading a planted
  worktree config. The tests above are the measurement; if one fails, stop and record it for the owner.
- `ts-0243-zv` measured that the sandbox denies the agent's Bash a write to the worktree's `.git` file and to
  `commondir`, `gitdir` and `config.worktree`, with commits working, and `ts-0249-zx` writes those denials. This item
  stays as the second wall: Claude's Edit and Write tools run outside the sandbox (S14 design), held back from the
  `.git` file only by a deny rule.
- This item is useful before `ts-0249-zx`: it changes only how Collide calls git.
- Area: `host` only (`workspace.rs`, the callers above).

### Built

- Git version and keys: git 2.50.1 (Apple Git-155), read from its own `git-config` manual only. The keys that make git
  run a program, as the manual lists them: `core.fsmonitor`, `core.sshCommand`, `core.pager`, `core.editor`,
  `core.askPass`, `core.alternateRefsCommand`, `core.hooksPath`, `diff.external`, `diff.<driver>.command`,
  `diff.<driver>.textconv`, `filter.<driver>.clean` and `.smudge`, `merge.<driver>.driver`, `gpg.program`,
  `gpg.<format>.program`, `gpg.ssh.defaultKeyCommand`, `credential.helper`, `sequence.editor`, `gc.recentObjectsHook`,
  `uploadpack.packObjectsHook`, `pager.<cmd>`, `trailer.<key>.command`, `difftool`, `mergetool` and `guitool` commands.
  `PROGRAM_KEYS` in `host/src/workspace.rs` sets 15 of them off (the item's eight, plus `core.askPass`,
  `core.alternateRefsCommand`, `gpg.openpgp.program`, `gpg.x509.program`, `gpg.ssh.program`,
  `gpg.ssh.defaultKeyCommand`, `sequence.editor`, `gc.recentObjectsHook`), and `core.hooksPath` is `/dev/null`
  beside them.
  Each is left empty (git's "none") except `core.fsmonitor=false` and the editors, which are `:` (git's own no-op).
  Left out, with the reason, in the module notes of `workspace.rs` ("A planted `.git` file"): `uploadpack.
  packObjectsHook` (protected config only, never a repository's), `pager.<cmd>` and `trailer.<key>.command` (no
  terminal, no `--trailer`), `diff.*`, `merge.*` and `filter.*` drivers (defined by name in the person's config, so
  the agent can only pick a name, and the diffs pass `--no-ext-diff` and `--no-textconv`), the `difftool`,
  `mergetool` and `guitool` commands (Collide runs none of those tools), `credential.<url>.helper` and
  `remote.<name>.*` (a fetch or push, which Collide does not make in a worktree).
- Measured with real git before the code: a worktree whose `.git` file names a git folder inside the worktree with
  `core.fsmonitor`, `core.hooksPath` and `diff.external` set runs all three under plain git (`status`, `diff` and
  `commit`). With `--git-dir` from the record, `--work-tree` and the `-c` list, `status`, `diff`, `add`, `commit`,
  `rev-parse`, `rev-list`, `ls-files`, `merge-tree --write-tree`, `cat-file` and `log -p` ran no marker. Two things
  this showed: an empty `diff.external` makes a `git diff` without `--no-ext-diff` fail loudly ("cannot run"), which
  is the safe way to fail and costs nothing, since every diff Collide runs passes `--no-ext-diff`; and `git worktree
  remove` refuses a worktree whose `.git` file does not point back to the repository ("validation failed"), before it
  looks at the worktree's status.
- The one place: `Git` in `host/src/workspace.rs` gained `for_worktree(work_tree, git_dir)` (a runner pinned to the
  recorded git folder) and a private `acting_on(git_dir)` (the `-c` keys only, for a call in the repository that
  acts on a worktree). `command` puts `guard_args` before git's arguments, so `run`, `run_with_input`, `text` and
  `merge_check` all get it. `default_hooks(git_dir)` is `<repository>/.git/hooks` for a linked worktree.
- `BuiltinWorkspace`: `tree_git()` (pinned runner from the record; an error when no git folder is recorded, so no git
  runs in such a worktree), `head()`, `commit_leftovers(subject, body)` (moved from `quick_run.rs`, same commands and
  same message), `git_file_mismatch()` (reads the `.git` file, compares it with the record, resolving links).
  `refuse_dirty`, `refuse_unmerged` and `change_is_in_base` use `tree_git()`; `remove` runs `git worktree remove` with
  `acting_git()`.
- Callers in a run's worktree, now through that one function: `file_run.rs` (`record_head`, `worktree_head`, both
  through `BuiltinWorkspace::head`; `warn_of_changed_instructions`), `file_run/quick_run.rs` (`commit_leftovers`),
  `file_run/accept.rs` (`refuse_dirty` and the removal, inside `BuiltinWorkspace`), `instruction_warning.rs`
  (`changed_instruction_files` and `instruction_warning` take the recorded `git_dir`; this was a caller the item did
  not list), `task_changes.rs` (`RunInput.workspace` is a `WorktreeRef { path, git_dir }`; `RunSpan::git` pins the
  runner when the span's folder is the worktree) and `daemon.rs` (`task_changes`, `task_diff`, `commits_of_span`).
  `FileRuns::worktree_of(run)` gives the path with the recorded git folder, and `None` for a worktree with none.
- Callers not in a worktree, not changed: `commit.rs` (`--commit`, the person's own checkout), `checkout.rs` and
  `run_cli.rs` (the folder the person runs `collide` in), `boards.rs` (the board's checkout; `worktrees` runs in the
  repository), `git_objects.rs` (the repository's objects, with `GIT_DIR` set and a cleared environment), `git_fetch.rs`
  (mirrors), `run_diff.rs` and `quick_run.rs` `diff` (run in the repository, over `base..branch`; they also pass
  `--no-ext-diff` and `--no-textconv`), `accept.rs` merge and checks (the person's checkout), `discard.rs`
  (`branch_head`, `worktree prune` and `branch -D` in the repository), `BuiltinWorkspace` `worktree add`, `branch -D`
  and `for-each-ref` (the repository; `worktree add` runs before the agent has the worktree).
  `run_hosts::remote_hosts` (ts-0248-nz) runs `git remote get-url` in `RunContext.repo`, the main checkout, which the
  agent cannot write: it does not need the treatment. ts-0249-zx's denials (the `.git` file, `commondir`, `gitdir`,
  `config.worktree`) are the first wall; this item is the second.
- The mismatch is noted in the run's log by `FileRuns::note_git_file`, called from `record_head` for the end head of
  a phase: "run R: <worktree>/.git names X, not the recorded git folder Y; git runs in the recorded one".
- The record: `BuiltinWorkspace::provision` reads `rev-parse --absolute-git-dir` right after `git worktree add` and
  keeps it; `FileRuns::sync` stores it in `RunContext.git_dir` (the store's run context), and `restored_workspace`
  reads it back, so the record survives a daemon restart. The restored-workspace test below covers that side.
- Tests (all first written, then seen red): `host/tests/worktree_git.rs` (8 tests):
  `a_planted_fsmonitor_is_not_run_by_collide_s_status_head_commit_or_removal`,
  `a_planted_hooks_path_is_not_run_by_collide_s_commit`,
  `a_hook_in_the_repository_s_own_hooks_folder_still_runs_on_collide_s_commit`,
  `in_a_normal_worktree_head_and_the_leftover_commit_answer_as_git_does`,
  `a_git_file_that_names_another_folder_is_reported_and_the_recorded_folder_is_used`,
  `a_git_file_that_is_gone_is_reported`, `a_workspace_restored_from_its_record_uses_the_recorded_folder`,
  `a_workspace_with_no_recorded_git_folder_runs_no_git_in_the_worktree`. `host/src/workspace.rs` `tests` (5, the list
  of arguments: each key present, the pin, no hooks, an unpinned call). `host/src/task_changes.rs` `tests`:
  `a_planted_diff_external_is_not_run_for_a_worktree_s_changes_and_the_patch_is_still_returned`. Each planting test
  first runs plain git in the planted worktree and asserts the marker is written, so the plant is known to work.
- Seen red at runtime (the guard in `Git::command` switched off for the run, then put back): the fsmonitor test
  ("status ran the planted fsmonitor"), the hooks-path test ("Collide's commit ran the planted hook"), the restored
  test, the mismatch test (the recorded head was not used), and the `task_changes` test ("core.fsmonitor ran"). The
  `diff.external` half of that last test was green before the change: every diff Collide runs already passes
  `--no-ext-diff`, so it is a regression guard, and the `-c diff.external=` is the second wall. Not red by nature:
  the normal-worktree test, the repository's-own-hook test, the `.git`-file-gone test, the no-record test, and the
  argument-list tests (the function existed when they were written).
- Existing tests: `host/tests/adapters/claude/instruction_warnings.rs` calls `changed_instruction_files` and
  `instruction_warning` with one more argument (`&repo.git_dir()`); no assertion changed.

### Decisions for the owner

- **No hook runs on Collide's own git calls (`core.hooksPath=/dev/null`).** Built first with the repository's own
  `hooks` folder; changed by the coordinator at review. A hook in `<repo>/.git/hooks` often runs what the worktree
  defines (a pre-commit framework's config, a package script, the project's build or tests), which the agent writes,
  and Collide's commit runs outside the sandbox, so running it is the same hole this item closes. The agent's own
  commits, made in its sandboxed Bash, still run the hooks. Cost: the person's hooks do not run on Collide's leftover
  commit. `a_hook_in_the_repository_s_own_hooks_folder_does_not_run_on_collide_s_commit` checks it (red before).
- **A worktree with no recorded git folder runs no git.** `tree_git()` is an error, and `worktree_of` is `None`, so
  `task.changes` shows "no changes recorded" for such a run.
  Alternative: fall back to the plain runner, which reopens the hole for an old record. A run's git folder is stored
  by `sync` right after `provision`, so only a worktree that never got one is affected. Recommend mine.
- **`diff.external` and the other string keys are set to an empty string.** A `git diff` without `--no-ext-diff`
  then fails with "cannot run" instead of running anything; all of Collide's diffs pass the flag. Alternative: a
  real no-op program such as `true`, which would let a missing flag go unnoticed. Recommend mine.
- **`.gitattributes` filters and drivers are not overridden.** The agent can write `.gitattributes` in the worktree,
  but only to name a `filter`, `diff` or `merge` driver; the program a name stands for comes from the person's
  config. Alternative: refuse `git add -A` when the tree has a `.gitattributes` that names a driver the person's
  config defines. That blocks real repositories (Git LFS), so I did not. Recommend leaving it, and noting that a
  person's own filter runs on the agent's files, as it does for any checkout.
- **The mismatch is logged at the end of each phase only** (`record_head` for the end head), not on every call. One
  line per phase is enough for the person to see it; a line per git call would repeat. Recommend mine.
- **`changed_instruction_files` and `instruction_warning` take the recorded `git_dir`.** The item's list of callers did
  not include `host/src/instruction_warning.rs`, which runs `git diff` and `git ls-files` in the worktree before each
  phase. It is public, so its signature changed (five test call sites got one more argument). Alternative: keep the
  old signature as an unpinned wrapper, which leaves a public way to run git unpinned. Recommend mine.
- **Plan text, proposed.** Stage 3e, "Collide's own git calls": add "Every call also passes `-c` for `core.fsmonitor`,
  `core.hooksPath` (set to `/dev/null`: no hook runs on Collide's own calls), the pager, editor, askpass, ssh, gpg
  and credential
  keys, and `diff.external`; `git worktree remove` gets the same keys."

### Not done, by design

- A test for the log line itself: `FileRuns::note_git_file` is two lines over `git_file_mismatch`, which is tested;
  the log needs a running daemon. Review may want one in `ts-0259-tq`'s real runs.
- Filters and drivers named by `.gitattributes`: see the fourth decision.
- The sandbox's own denials on the `.git` file, `commondir`, `gitdir` and `config.worktree`: `ts-0249-zx`.
- No wire type, app or pack changed, so `pnpm gen` was not run and no Playwright suite was needed.
