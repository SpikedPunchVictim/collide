---
id: ts-0438-cz
kind: task
status: ready
title: "Red-team a plan, within a budget"
owners: []
links:
  - { type: blocked-by, to: ts-0437-ay }
  - { type: blocked-by, to: ts-0414-tn }
---

## Goal

Build the red-team pass, its pre-mortem mode and the budget meter.

## Success criteria

- A pass adds entries under `### Red-team` and changes nothing else; its agent's spans hold no write call. Pre-mortem
  writes under `### Pre-mortem`.
- Accepting a finding leaves an `Accepted:` line, and dismissing one `Dismissed:` with the reason.
- The meter warns at 85%, the Queue at the budget, and the session goes on. The pass's spend is shown apart.

## Tests

- The fake adapter for both modes; scripted telemetry.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
