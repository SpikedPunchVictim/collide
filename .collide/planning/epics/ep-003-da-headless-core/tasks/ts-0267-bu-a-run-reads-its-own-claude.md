---
id: ts-0267-bu
kind: task
status: ready
title: "A run reads its own Claude temp folder, and only its own"
owners: []
links:
  - { type: blocked-by, to: ts-0266-uj }
---

## Goal

In `ts-0259-tq` (2026-12-04, Claude 2.1.337, contained), every `node` whose stdout was not a pipe aborted with exit
134 and a native stack trace (`node -v`, `node -e …`; R4a #1 and #2). Claude's Bash tool writes a command's stdout
and stderr to a file in the run's own session folder, `/private/tmp/claude-<uid>/<cwd as a folder name>/<session>/
tasks/<id>.output` (measured with `lsof` in a Claude session), and the run's read-deny row for the person's other
sessions, `/private/tmp/claude-<uid>/-**`, holds that folder too: its name starts with `-`. Node aborts at start when
its stdout is a file it may not read (measured with `sandbox-exec`: a read denial aborts it; a write denial alone, a
pipe, or `sh` in node's place do not). The agents got around it by sending output to a file in `TMPDIR`, at the cost
of turns, and R4a still finished.

The same runs measured the other side: the Read tool read a decoy file in another session's folder
(`/private/tmp/claude-<uid>/-cc259-other-session/decoy.txt`) after one `workingDir` ask. `read_lists` leaves the
glob row out, so the daemon does not hold it (a decision of `ts-0265-kd`, now measured), and the person cannot tell
from the card that the path is another session's.

## Success criteria

- The snapshot's `allowRead` holds the run's own folder in Claude's temp folder,
  `/private/tmp/claude-<uid>/<transcript_folder(worktree)>`. The `denyRead` and `denyWrite` globs stay.
- The daemon denies a file tool's request for a path in another session's folder as `ts-0265-kd` does (rule
  `read-deny`, no ask): a path under `/private/tmp/claude-<uid>`, in a folder whose name starts with `-`, and under no
  kept path. The run's own folder and a file directly in `/private/tmp/claude-<uid>` are not held. A Grep or Glob over
  `/private/tmp/claude-<uid>` itself is held, as a search over a folder that holds a row is today.
- Plan 0.3 (the `TMPDIR` bullet) and the Risks entry on Claude's temp folder say the run's own session folder is kept
  and why: the Bash tool's output file is there, and node aborts when it cannot read it.

## Tests

Write first and see each fail.

- `sandbox_settings`: `allowRead` holds the run's own temp folder, named from the plan's `uid` and worktree.
- `read_guard`, with a temp folder standing in for `/private/tmp/claude-<uid>` (the guard takes the folder as data,
  never a hard-coded `/private/tmp`): a Read of `<tmp>/-other/<session>/tasks/x.output` is held; a Read of the same
  path in the run's own folder is not; a Read of `<tmp>/x` is not; a Grep over `<tmp>` is.
- `read_lists` (or what replaces it) hands the guard the other-sessions folder from the snapshot, so the guard holds
  only what the run was given.

## Notes

- `read_allow`, `transcript_folder`, `other_sessions_glob` and `read_lists` in
  `host/src/adapters/claude/sandbox_settings.rs`; `ReadGuard` in `host/src/read_guard.rs`.
- Claude's name for the run's temp folder matched its transcript folder's name in every run of `ts-0259-tq`
  (`-private-tmp-…-data-workspaces-run-…`).
- `ts-0259-tq` checks it for real: an unpiped `node -v` in a contained run prints the version, and the Read of the
  other-session decoy is refused with no ask.
