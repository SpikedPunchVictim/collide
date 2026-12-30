---
id: ts-0368-qu
kind: task
status: done
title: "Run gates, and check read-only and protected files at a phase's end"
owners: []
links:
  - { type: blocked-by, to: ts-0365-ce }
---

## Goal

Enforce what a phase may change, and run its gates (0.5, 0.9).

## Success criteria

- Gates run at a phase's end and at named points, twice in one run when asked, each with its own entry.
- A `readOnly` phase fails when HEAD, a tracked file or an untracked file that is not ignored changed outside
  `phase.dir`; the message names the files.
- `protectedPaths` with `at: phase-end` fails the phase the same way.
- A range that edits the agent tool's config flags the run; the next automatic phase does not wait, and integrate
  does.

## Tests

- One violation and one clean case per rule. `check_read_only` exists in the engine.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- Dogfooded via `collide/review-agy` (`run-1798589556573-912`, `a7946ca4`); c1–c4 all met. Verified: `workflow_engine` 21/21, `phase_checks` 14/14 (`--test-threads=1`), `names: ok`. Carry (`r2-H-2`, non-blocking): fallback `check_read_only_unchanged` path uses `Git::text` which trims leading whitespace on porcelain status line 1.
