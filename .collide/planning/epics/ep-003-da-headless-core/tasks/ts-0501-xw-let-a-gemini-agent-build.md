---
id: ts-0501-xw
kind: task
status: ready
title: "Let a Gemini agent build"
owners: []
links:
  - { type: blocked-by, to: ts-0500-kn }
  - { type: blocked-by, to: ts-0452-gb }
---

## Goal

Run a phase that writes code with a Gemini model, through the same traits as Claude Code.

## Success criteria

- A task goes from launch to review with a Gemini builder: live output, permission requests in the Queue, stop, resume,
  cost or tokens, and the commit.
- It runs only inside Stage 3f's sandbox, with the never-list in its own config, and is refused without either.
- An alias names a Gemini model. What the tool cannot do is shown before launch, not found out in the run.
- A run may build with Gemini and review with Claude, and the other way round.

## Tests

- The adapter's suite on a scripted fake, as Claude's has. One real run by the owner, under a cap.

## Notes

- IMPLEMENTATION_PLAN.md: 0.3 (the adapter traits), Deferred, "Other agent tools". `ts-0499-dk` names it as a builder.
