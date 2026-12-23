---
id: ts-0476-rx
kind: task
status: ready
title: "Keep workspaces in step with their line"
owners: []
links:
  - { type: blocked-by, to: ts-0467-ym }
  - { type: blocked-by, to: ts-0353-vr }
---

## Goal

Show how far a workspace's base is behind, and sync it (0.4).

## Success criteria

- A workspace whose base moved shows by how many commits, and whether accept would conflict.
- A pack's `sync` runs as a `script` phase or before `integrate`. A failed sync leaves the workspace as it was.

## Tests

- A line moved with and without a conflict; the failed sync.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
