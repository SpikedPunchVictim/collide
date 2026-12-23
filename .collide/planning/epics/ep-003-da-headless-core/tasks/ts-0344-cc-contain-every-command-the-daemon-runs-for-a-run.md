---
id: ts-0344-cc
kind: task
status: ready
title: "Build one containment spec for every command the daemon runs for a run"
owners: []
links:
  - { type: blocked-by, to: ts-0343-vc }
---

## Goal

Give the daemon one function that builds the Stage 3f containment for a run's gates, provisioning commands and
workspace hooks. The profile, the proxy and `HookExecutor` exist (`ts-0316-hb`, `ts-0317-qn`), but nothing in the
daemon passes them a containment (read in the code, 2026-12-23).

## Success criteria

- One host function returns the `ContainmentSpec` from the run's worktree, run temp, board cache, extra write paths,
  read-deny rows and the board's hosts, every path as its real path. It calls `build_seatbelt_config`.
- A command contained this way gets its own CLI token, the agent scrub of 0.2, and the empty `credential.helper` of
  Stage 3e.
- Providers and `integrate` stay outside, and a test names them.
- A command the function cannot contain is refused, never run uncontained.

## Tests

- Host tests for the spec of a given run, for the scrubbed environment, and for the refusal on a missing worktree.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- One proxy per shim built from the same inputs is the simple reading of the plan's "a proxy per run, in the shim";
  record the choice.
