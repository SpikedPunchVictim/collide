---
id: ts-0453-ss
kind: task
status: ready
title: "Let a board add its own denies"
owners: []
links:
  - { type: blocked-by, to: ts-0452-gb }
---

## Goal

Read a committed `.collide/policy.yaml` and a personal one, denies only (open question 14).

## Success criteria

- The repo policy is in the trust hash and the protected files, shows at trust, and is read from the line's commit. An
  agent's edit in its worktree changes nothing in its own run.
- A repo policy with an allow is refused, naming the key.
- The denies apply to Claude's runs too, or the item says why not.

## Tests

- Trust, protected-file and own-run cases; a broken file stops the start with its line.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3g: The policy engine for other agents.
