---
id: ts-0378-hc
kind: task
status: review
title: "Start an agent where its workflow says"
owners: []
links:
  - { type: blocked-by, to: ts-0372-qr }
---

## Goal

Build `start: root | workspace | <folder>` (0.4; revision 22).

## Success criteria

- `agentWorktrees: true` starts at the line root by default, any other workflow in its workspace, and a folder start
  in that folder. The preview names each and warns for the person's checkout.
- `start: root` is refused for a `readOnly` role, an experiment arm and an untrusted author's task, also from a
  per-board override.
- A task write at a root with a live phase is committed by `record` in the same step; a second root-started phase on
  the line waits; an agent's edit of a root file is flagged.

## Tests

- One test per start, refusal and flag.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
