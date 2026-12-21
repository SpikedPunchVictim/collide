---
id: ep-009-pm
alias: run-ux
kind: epic
status: ready
title: "High-value run UX, review feedback loops and onboarding"
owners: []
links: []
---
## Goal

Make Collide dramatically more useful day-to-day once the Milestone B vertical slice (`ep-007-mr`) is live: inline
PR-style diff commenting for re-prompts, pre-launch task quality preflight, phase checkpoints with one-click rewind,
zero-config stack presets, early cross-model read-only reviewers, promoting rulings to repo instructions, and
optional cross-OS notifications.

## Success criteria

- Every item `ts-0326-ak` through `ts-0332-mz`, plus `ts-0337-aw`, is `done`.
- Users can review diffs inline, rewind bad fix rounds, catch incomplete tasks before spending tokens, onboard a new
  repo without authoring `pack.yaml`, opt in to OS notifications and run-bound Stay Awake, and feed owner rulings back
  into repo instructions.

## Notes

Owner decisions (2026-12-14):
- Notifications (`ts-0332-mz`) must be strictly optional (opt-in / toggleable in Settings) and designed behind a
  cross-OS abstraction so macOS ships first and Linux/Windows follow cleanly.
- All items here follow the Milestone B vertical slice (`ep-007-mr`).
