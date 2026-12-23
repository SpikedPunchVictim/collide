---
id: ts-0430-hu
kind: task
status: ready
title: "Check the Tracks tools with a real agent (owner's cap)"
owners: []
links:
  - { type: blocked-by, to: ts-0429-af }
---

## Goal

Measure whether a real agent uses the Tracks tools rightly.

## Success criteria

- The Tracks request of 0.11 runs three times with Claude Code haiku on the fixture, and passes at two of three.
- Counts, times and costs are recorded here, and the owner's walkthrough as owner judgement.

## Tests

- An opt-in contract test behind `COLLIDE_REAL_AGENT=1`, never in the default suite.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
- Needs a cap from the owner first.
