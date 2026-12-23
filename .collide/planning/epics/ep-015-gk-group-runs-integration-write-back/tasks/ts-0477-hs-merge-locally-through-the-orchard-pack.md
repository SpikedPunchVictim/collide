---
id: ts-0477-hs
kind: task
status: ready
title: "Accept through the pack's local merge"
owners: []
links:
  - { type: blocked-by, to: ts-0466-nq }
  - { type: blocked-by, to: ts-0389-zu }
---

## Goal

Build `orchard/merge-local`, the pack's own integrate.

## Success criteria

- Accepting a run merges into the base ref and records. A conflict changes no checkout.
- Accepting while the board root is in a rebase waits, and the Queue says why.
- A gate that fails on `run.before_integrate` blocks accept, with the reason.

## Tests

- The pack's tests on real git repos.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
