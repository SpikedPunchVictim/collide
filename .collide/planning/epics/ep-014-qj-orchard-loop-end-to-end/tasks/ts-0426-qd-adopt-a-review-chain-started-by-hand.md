---
id: ts-0426-qd
kind: task
status: ready
title: "Adopt a review chain started by hand"
owners: []
links:
  - { type: blocked-by, to: ts-0423-eg }
  - { type: blocked-by, to: ts-0382-rg }
---

## Goal

Take over a chain in flight at its next review round.

## Success criteria

- Round numbers go on from the chain's round records, and its worktree is used as it is.
- A chain whose records do not agree is refused, with what differs.

## Tests

- A fixture chain with two rounds done; one with a gap.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
