---
id: ts-0375-zw
kind: task
status: ready
title: "Build prompts from templates, artifacts and linked items"
owners: []
links:
  - { type: blocked-by, to: ts-0362-mp }
---

## Goal

Build a phase's prompt from the pack's template or an earlier phase's artifact, with the task's linked items (0.7).

## Success criteria

- A template renders with declared values only; a missing artifact fails the phase and names it.
- Linked items are fenced as text from outside, and never read as instructions of Collide.
- `launch` parameters are typed, have defaults, and reach the prompt. `when:` reads run state, per instance for a
  fan-out.

## Tests

- Snapshot tests; a task whose text tries to close the fence.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
