---
id: ts-0478-ur
kind: task
status: ready
title: "Accept a run as a pull request"
owners: []
links:
  - { type: blocked-by, to: ts-0466-nq }
  - { type: blocked-by, to: ts-0370-hy }
---

## Goal

Build `github/pull-request` in the built-in GitHub pack (0.4; S11; R5).

## Success criteria

- Accept pushes and opens a PR linked to the issue with no closing keyword. The run is `integrating` until the PR
  merges; then the issue closes through the accept operation.
- A PR closed unmerged goes to the Queue. A second accept opens no second PR.
- A dependent task waits for the merge commit to be on the line.
- One board runs one task with a local merge and one with a PR at once, each accepted its own way.

## Tests

- The fake `gh` for each state; a restart while waiting.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
- The live check is on a throwaway repo and is the owner's, as `ts-0177-hd`.
