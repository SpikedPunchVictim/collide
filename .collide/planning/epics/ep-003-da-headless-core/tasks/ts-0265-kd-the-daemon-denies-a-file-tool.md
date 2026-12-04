---
id: ts-0265-kd
kind: task
status: ready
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
