---
id: ts-0365-ce
kind: task
status: ready
title: "Run `script` phases and decision scripts"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
  - { type: blocked-by, to: ts-0344-cc }
---

## Goal

Run a pack's `script` phases and `then:` scripts under a shim, contained, and take their answers.

## Success criteria

- An undeclared token makes the decision `error`, and the message names it.
- A `script` phase with `agentWork: true` may report `usage`, shown apart from measured totals, and `limited`, which
  pauses other runs on the account. From any other phase both are refused.
- An agent phase's environment has no `COLLIDE_REPORT`.

## Tests

- One test per criterion with fixture scripts; a killed script.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
