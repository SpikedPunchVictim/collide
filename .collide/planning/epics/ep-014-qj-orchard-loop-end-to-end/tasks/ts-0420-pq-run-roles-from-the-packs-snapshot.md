---
id: ts-0420-pq
kind: task
status: ready
title: "Run each role from the pack's snapshot"
owners: []
links:
  - { type: blocked-by, to: ts-0419-na }
---

## Goal

Pass roles, settings and MCP config from the snapshot, so a reviewer in the builder's worktree does not load the
builder's edits (0.3).

## Success criteria

- Roles are passed as `collide-orchard-<role>`, with `--setting-sources user`, `--settings`, `--mcp-config` and
  `--strict-mcp-config`.
- A settings hook added to the build worktree's `.claude/settings.json` does not run in the reviewer's session.
  Positive control: it does without the snapshot flags.

## Tests

- The launch line per role with the fake; the hook check with real Claude is opt-in and needs the owner's cap.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
