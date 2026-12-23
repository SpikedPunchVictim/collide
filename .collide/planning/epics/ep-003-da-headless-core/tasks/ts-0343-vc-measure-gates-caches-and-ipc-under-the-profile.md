---
id: ts-0343-vc
kind: task
status: ready
title: "Measure the gates, the caches and IPC under the whole-process profile"
owners: []
links: []
---

## Goal

Measure what the board's own gates need under the Stage 3f profile (open questions 24, 30 and 36; S14 Q4, Q8 and Q10).

## Success criteria

- `cargo test` and Playwright on Collide's repo are run under the profile, with the count that passes and the mach
  services Chrome needs.
- `~/.npm` read-only, a crate missing from the private cache, and a warm offline build are measured.
- The record gives the smallest mach allowlist for a shell and a gate, what a shell loses when its startup files
  cannot be read, and the narrowest set of git refs that still lets `git commit` work in a linked worktree.
- It says whether Seatbelt's denials can be read per run from the unified log, and at what cost.

## Tests

- The scripts in the spike folder print each measurement and restore what they change.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- S15 E4 and E5 measured Vitest and warm cargo; do not repeat them. Q7 (an agent's login in a per-run folder) is
  measured at each agent's adapter, not here.
