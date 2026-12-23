---
id: ts-0482-gv
kind: task
status: ready
title: "Verify a spike's numbers by running them again"
owners: []
links:
  - { type: blocked-by, to: ts-0481-ya }
---

## Goal

Build the verify gate and the cost preview.

## Success criteria

- A `repro:` whose output drifts outside its tolerance fails; one that needs an hour idle is `unverified`. Sampling
  and a verify budget are honoured.
- It asks before running a teammate's scripts, and shows them.
- The preview's estimate shows instances, merge and verify separately.

## Tests

- A drift inside and outside; the ask; the estimate's sum.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
