---
id: ts-0267-bu
kind: task
status: done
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

### Built

- `host/src/adapters/claude/sandbox_settings.rs`:
  - `read_allow` adds the run's own folder in Claude's temp folder, `/private/tmp/claude-<uid>/<transcript_folder(
    worktree)>`, through `real_path`. It keeps the part that is not there yet (Claude makes the folder at session
    start), and `/private/tmp` is already the real path. `denyRead` and `denyWrite` keep the `-**` glob.
  - New private `claude_temp_folder(uid)`; `other_sessions_glob` is built from it and the const `OTHER_SESSIONS`
    (`/-**`), so the glob and the folder it names have one source.
  - `read_lists` now returns a `ReadLists { deny, keep, sessions }`. `sessions` is each `denyRead` entry of the shape
    `<absolute folder>/-**`, without the glob. A `-**` or `/b/**` entry is not one.
- `host/src/read_guard.rs`: `ReadGuard` has a new field `sessions`. `denies` also holds a real path whose first word
  after a sessions folder starts with `-` (`in_another_session`), unless it is under a kept path. `holds_a_row` also
  counts a sessions folder, so a Grep or Glob over it or over an ancestor is held. A file directly in the sessions
  folder, and a folder whose name does not start with `-`, are not held. The guard reads no hard-coded path.
- `host/src/file_run.rs`: `read_guard` passes `ReadLists.sessions` to the guard. No wire change.
- Golden files `generated-settings.{contained,ask-everything}.golden.json` gain the `allowRead` entry
  `/private/tmp/claude-501/-golden-work` (rewritten by `settings_golden_is_what_the_adapter_generates_in_both_modes`).
- Tests, `host/tests/read_guard.rs` (the `Rig` gets a temp folder `tmp/claude` with `-mine` kept and `-other`):
  `a_read_in_another_sessions_temp_folder_is_held`, `a_write_in_another_sessions_temp_folder_that_is_not_there_yet_
  is_held`, `a_read_in_the_runs_own_temp_folder_is_not_held`, `a_file_directly_in_the_temp_folder_is_not_held`,
  `a_folder_of_the_temp_folder_whose_name_does_not_start_with_a_dash_is_not_held`,
  `a_grep_or_a_glob_over_the_temp_folder_is_held_and_one_over_the_runs_own_folder_is_not`,
  `a_link_in_the_working_folder_to_another_sessions_folder_is_held`,
  `a_guard_with_no_session_folder_holds_nothing_in_the_temp_folder`.
  `host/tests/adapters/claude/sandbox_settings.rs`: `the_runs_own_temp_folder_in_claudes_is_read_again_by_the_
  transcript_folders_name`, `the_read_lists_of_the_settings_are_the_rows_the_kept_paths_and_the_other_sessions_folder`
  (changed), `only_a_glob_of_the_shape_folder_slash_dash_stars_is_a_sessions_folder`.
- Red at runtime, with the new field and struct present but no logic: `a_read_in_another_sessions_temp_folder_is_held`,
  `a_write_in_another_sessions_temp_folder_that_is_not_there_yet_is_held`,
  `a_grep_or_a_glob_over_the_temp_folder_is_held_and_one_over_the_runs_own_folder_is_not`,
  `a_link_in_the_working_folder_to_another_sessions_folder_is_held`, and the three sandbox tests above. The "not held"
  tests passed before the change, as they guard what must stay.
- No end-to-end test in `read_deny.rs`: the daemon's snapshot names the real `/private/tmp/claude-<uid>`, and no test
  may make or read a file there. The guard's tests use a temp folder as data instead.

### Decisions for the owner

- **The guard reads the folder from the snapshot's glob row**, not from a second settings key. Alternative: a plain
  `sessions` field in the snapshot. Recommend the glob: the run was given exactly that row, and nothing else to keep in
  step.
- **The sessions folder is compared as written in the snapshot** (it is a real path when the plan made it). The guard
  does not resolve it again. Recommend keeping it.
- **Plan text** (not edited; proposed). 0.3, the `TMPDIR` bullet, replace "... and the run's Bash still worked; a
  denial of the whole folder breaks Claude's Bash (measured)." with: "... The run's own folder there,
  `/private/tmp/claude-<uid>/<its working folder as a name>`, is read again (`allowRead`): the Bash tool writes a
  command's stdout and stderr to a file in it, and node aborts at start when its stdout is a file it may not read
  (`ts-0259-tq`, measured). A denial of the whole folder breaks Claude's Bash (measured). The daemon denies a file
  tool's request for a path in another session's folder itself, as for the other read-deny rows."
  Risks, "Claude's temp folder is shared by the person's sessions", add after "which held with the run's Bash working":
  "The run's own session folder is kept, since the Bash tool's output file is there and node aborts when it cannot read
  it; the Read tool reached another session's folder after one ask (`ts-0259-tq`, measured), so the daemon denies a
  file tool's request for it (`ts-0267-bu`)."

### Not done, by design

- The real check (an unpiped `node -v` in a contained run, and the Read of the other-session decoy refused with no ask)
  is `ts-0259-tq`.
- A Bash command that names another session's folder still reaches the sandbox's own denial; the daemon holds file
  tools only, as `ts-0265-kd` decided.

### Review

- Decisions accepted as recommended. Plan text applied to 0.3 (`TMPDIR`) and Risks as proposed.
