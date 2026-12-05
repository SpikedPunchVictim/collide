---
id: ts-0265-kd
kind: task
status: done
title: "The daemon denies a file tool the run's read-deny paths"
owners: []
links:
  - { type: blocked-by, to: ts-0264-aa }
---

## Goal

The run's read-deny list (`ts-0249-zx`) holds for Bash through the sandbox, and for Claude's file tools through
`Read()` deny rules. A row that holds a path the run keeps reading has no `Read()` rule, because Claude's deny wins
over its allow and the rule would deny the kept path too. Two rows are like that: Collide's data folder (the run's
own folder is kept) and `~/.claude/projects` (the run's own transcript folder is kept). `ts-0249-zx` named this gap
as inferred; `ts-0259-tq` measured it (2026-12-04, contained): the Read tool on another run's `build/spec.json` and
on another project's transcript each asked the person (`Path is outside allowed working directories`); allowed,
both were read, and the other transcript's text went into this run's transcript and journal.

A person who sees that Read card cannot tell that the path is another run's or another project's. The daemon
answers such a request itself, with a deny, as it answers a request when no person is present (`ts-0251-fc`) and a
held host (`ts-0253-et`). This is the owner's delegated call (2026-12-04): it makes the list hold as the plan meant.

## Success criteria

- A permission request of a file tool whose path is under a row of the run's read-deny list, and not under a path
  the run keeps (its worktree, its run folder, its transcript folder, the socket, the toolchain cache), is denied by
  the daemon with no Queue item and no wait. The file tools are Read, Edit, Write, MultiEdit, NotebookEdit, Grep
  and Glob; the path is the input's `file_path`, `notebook_path` or `path` (Claude Code sends no `paths` list), and
  each of `paths` for an adapter that sends one. Paths are compared as real paths (`real_path`; a part that does
  not exist is resolved by the part that does), so `..` and links do not get around it.
- The deny's message says in plain words that the path is outside what this run may read and not to try another
  way. It is written as the run's events as a refusal is: the request, the daemon's deny, and a `guard.decision` of
  layer `harness`, rule `read-deny`, scope `once`, actor `workflow`, with no path in the decision.
- A request for a path that is under no row asks as today (a Read of `/etc/hosts`, say), and so does one for a path
  the run keeps.
- Both guard modes.
- The rows and kept paths are the run's own plan, the one its snapshot was written from.

## Tests

Write these first, beside the refusal tests of `ts-0251-fc`:

- a Read of another run's file under the data folder: denied, a `harness` decision with rule `read-deny`, no Queue
  item;
- a Read of another project's transcript under `~/.claude/projects`: denied;
- a Read of a file in the run's own transcript folder, and of one in its own run folder: not denied by this rule;
- a Read through `..` from the worktree into the data folder, and through a link in the worktree that points there:
  denied;
- an Edit of a file under `~/.config/collide`: denied;
- a Read of a path under no row: a Queue item as today;
- the deny is the same in `ask_everything`.

## Notes

- The pattern: `refuse_permission`, `record_refusal` and `allow_held` in `host/src/phases.rs`. The rows and kept
  paths: `read_deny_rows` and `read_allow` in `host/src/adapters/claude/sandbox_settings.rs`; `SandboxPlan` in
  `core/src/sandbox_plan.rs`; `real_path` in `host/src/sandbox_plan.rs`. The request: `PermissionRequest`
  (`tool`, `input`, `paths`) in `core/src/agent.rs`; the ask profile already compares `paths` after `realpath`.
- `ts-0259-tq` checks it for real by running its read probe again.

### Built

- `core/src/presence.rs`: `RULE_READ_DENY` (`read-deny`), beside `RULE_NO_PERSON_PRESENT`, and
  `read_deny_message(request)`. The message names the tool (cut to plain characters, as `refusal_message` does), says
  the path is outside what the run may read or change and that no person is asked, and says not to try another way.
  It never holds the path.
- `host/src/read_guard.rs` (new): `ReadGuard { cwd, home, deny, keep }`, `ReadGuard::holds(request)` and
  `is_file_tool`. A request is held when its tool is Read, Edit, Write, MultiEdit, NotebookEdit, Grep or Glob and one
  of its paths has a real path under a row of `deny` and under no path of `keep`. The paths are the input's
  `file_path`, `notebook_path` and `path`, each of `paths`, and for a Glob the folder an absolute pattern starts in. A
  relative path is joined to `cwd`, and a path that starts with `~` to the home. Each path is checked twice, as
  written and with its `..` taken out by words alone, both through `real_path`.
- `host/src/adapters/claude/sandbox_settings.rs`: `read_lists(settings)` reads `sandbox.filesystem.denyRead` and
  `allowRead` from a snapshot's settings. **Which lists, and why:** the snapshot's, not a plan rebuilt from the
  config. They are exactly what the run was given, they survive a daemon restart, and `read_deny_rows` and
  `read_allow` made them. An entry with a `*` (the glob of the other sessions' folders) or that is not absolute is
  left out. A settings file with no `denyRead` gives `None`.
- `host/src/file_run.rs`: `FileRuns::read_guard(key)` reads `<runs>/<run>/snapshot/settings.json` and the phase's
  `spec.json` (for `cwd`). `None` when there is no snapshot or no list; a file that exists and cannot be read is
  logged and gives `None`, so the request asks as it did.
- `host/src/phases.rs`: `ReadGuardOf` and `PhasesConfig::read_guard_of`, given as `presence_of` and `host_facts` are.
  In the request loop `read_denied` is first, then presence, then held hosts, then ask. `refuse_permission` and the new
  `refuse_read` both call `deny_given`, which is the old body of `refuse_permission`; `record_refusal` takes the rule.
  The log line of a refusal now names the rule.
- `host/src/daemon.rs`: `read_guard_of` is wired to `FileRuns::read_guard`.
- Test fixture: `fake_claude.py` has `{{cwd}}`, `{{cwd_slug}}` and `{{run_dir}}` in the text of a `say`, and a
  `symlink` step (a link below the working folder), so a stream can name the paths of a run that does not exist yet.

Tests, all new:

- `host/tests/adapters/claude/read_deny.rs` (through the daemon and fake Claude): a Read of another run's token under
  the data folder, of another project's transcript, an Edit under `~/.config/collide`, a Read through `..` from the
  worktree, a Read through a link in the worktree, a Grep with a `path` in the data folder, and the same deny in
  `ask_everything` (each: denied, one `deny` by the workflow, one `harness` decision with rule `read-deny`, scope
  `once`, actor `workflow`, no program, no host, no Queue item). Asked as today: a Read in the run's own transcript
  folder, in its own run folder, of `/etc/hosts`, and a Bash request that names the other run's file.
- `host/tests/read_guard.rs` (13 tests, no daemon): kept paths, a path that does not exist yet, relative paths,
  `..` through a missing part, a link, `~`, `notebook_path` and `path`, no path, a Glob pattern, `paths`, a tool that
  is not a file tool.
- `host/tests/adapters/claude/sandbox_settings.rs`:
  `the_read_lists_of_the_settings_are_the_rows_and_the_kept_paths_without_the_glob` and
  `settings_with_no_sandbox_have_no_read_lists`.

Red at runtime: before any daemon code (the tests pin the message and the rule as text, so they compiled against the
old code), the seven deny tests of `read_deny.rs` ran and failed on "a Queue item was made for the request". The five
"asks as today" tests passed, as they should, since they guard what must not change. With `ReadGuard::holds` stubbed
to `false`, nine of the 13 `read_guard.rs` tests failed (the four that expect "not held" passed, as they should).

### Review fix

- A Grep or a Glob over a folder that holds a row (the temp root above the data folder, the home above
  `~/.claude/projects`) read what the row holds once the person allowed it. `ReadGuard::holds` now holds a search
  (`is_search`) whose folder holds a row (`ReadGuard::holds_a_row`). Tests in `host/tests/read_guard.rs`:
  `a_grep_or_a_glob_over_a_folder_that_holds_a_row_is_held` (red before the fix),
  `a_grep_over_a_folder_that_holds_no_row_is_not_held` and
  `a_read_of_a_folder_that_holds_a_row_is_not_held_by_what_the_folder_holds`. Plan 0.3's read-deny paragraph says it.
- Accepted: the four decisions below as recommended. The glob row's gap is measured in `ts-0259-tq` (the Read tool
  on a decoy in another session's folder).

### Decisions for the owner

- **A glob row is left to the sandbox.** `denyRead` holds `/private/tmp/claude-<uid>/-**` (the other sessions'
  folders). The run's own session folder also starts with `-`, and a request cannot tell them apart, so the glob is not
  applied to a file tool's request. Alternative: apply it and add the run's own session folder to `allowRead`. Recommend
  leaving it until a measurement shows the Read tool reaches another session's folder.
- **A path that cannot be resolved asks as today.** `real_path` fails on an error other than "not found". The
  alternative is to deny. Recommend asking: a person sees the card, and the tool fails on such a path anyway.
- **`..` is checked as written and as a tool may fold it.** A path through a missing folder then a `..` is held if
  either form lands in a row. Cost: a request for `<link>/../x` in the run's own folder, where the link leads
  elsewhere, may be denied for a path the tool would have read. Recommend keeping it.
- **A Glob's absolute `pattern` counts as a path** (the folder before its first glob character), because a Glob with no
  `path` and a pattern like `/data/**` reads there. The item named only `file_path`, `notebook_path` and `path`.
- **Plan text** (not edited; proposed). In 0.3, "How a Claude run is guarded", after the sentence on the read-deny
  list: "A request of a file tool for a path under a row of the list and under no path the run keeps is denied by the
  daemon, with no card: the `Read()` deny rules cannot hold the two rows that contain a kept path (Collide's data
  folder and `~/.claude/projects`). The decision is `harness`, rule `read-deny`, in both guard modes."

### Not done, by design

- A request that was already in the Queue when the daemon restarted is not re-checked: such a card was made before
  this rule, and the person answers it as before.
- The real check (the Read tool on another run's file and another transcript, in a real run) is `ts-0259-tq`.
- No change to the rows, to the kept paths or to the sandbox profiles (`ts-0249-zx` unchanged), and no wire change.
