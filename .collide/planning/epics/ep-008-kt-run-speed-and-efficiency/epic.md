---
id: ep-008-kt
alias: run-speed
kind: epic
status: active
title: "Run speed and token efficiency"
owners: []
links: []
---
## Goal

Cut end-to-end wall-clock duration and token overhead for Collide runs by eliminating cold build/install starts,
trimming per-phase context weight, replacing LLM glue turns with deterministic steps and fast-fail checks, preventing
cold-cache Queue stalls, and parallelizing non-overlapping work.

## Success criteria

- Every item `ts-0321-cf` through `ts-0325-ux` and `ts-0335-wx` is `done`.
- Worktree provisioning + initial incremental build drops from minutes to seconds on APFS (macOS) and CoW-capable
  Linux/Windows volumes.
- Non-interactive review/adjudication/acceptance phases no longer pay the 29–34K user-config start weight by default.
- Fast-fail deterministic checks and deterministic review briefs measurably reduce average task completion time.

## Notes

Follows the Milestone B vertical slice (`ep-007-mr`); each item links to the exact slice milestone it builds on.
