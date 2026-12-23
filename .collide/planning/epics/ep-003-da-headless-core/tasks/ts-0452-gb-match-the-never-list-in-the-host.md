---
id: ts-0452-gb
kind: task
status: ready
title: "Match the never-list against the commands other agents send"
owners: []
links:
  - { type: blocked-by, to: ts-0451-xe }
---

## Goal

Apply Stage 3e's word match to each request whose command Collide sees.

## Success criteria

- Every form in Stage 3e's corpus is refused, with the same words, through the ACP path.
- For an agent that sends a command only once approved, the agent's own config carries the list, and the code says so.
- Each refusal is a `GuardDecision` of the run.

## Tests

- The corpus over the fake ACP agent.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3g: The policy engine for other agents.
