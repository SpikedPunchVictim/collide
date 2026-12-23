---
id: ts-0401-cj
kind: task
status: ready
title: "Walk through launch, Queue and accept with real Claude (owner)"
owners: []
links:
  - { type: blocked-by, to: ts-0400-tc }
---

## Goal

The owner checks Stage 9a on real work.

## Success criteria

- Scenario 1 in full with real Claude: a fresh repo with no pack, a prompt, a finished run, accepted. The base ref has
  the change and the scratch task is `done`.
- One of Collide's own tasks goes from the Tasks page to accept, and one of its spikes through the planning spike
  workflow.
- The owner's time per scenario beside S6's limit, the errors and what was awkward are recorded here as owner
  judgement.

## Tests

- The opt-in real-Claude path of Stage 3c, on the engine.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
- The owner's item: real runs need a cap from the owner first. The spike part waits for Stage 9d's
  `collide/plan/spike`; the rest does not.
