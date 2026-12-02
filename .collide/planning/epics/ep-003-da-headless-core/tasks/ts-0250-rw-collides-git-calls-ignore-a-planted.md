---
id: ts-0250-rw
kind: task
status: ready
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
