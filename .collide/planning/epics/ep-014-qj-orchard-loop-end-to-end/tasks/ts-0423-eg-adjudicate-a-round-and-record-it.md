---
id: ts-0423-eg
kind: task
status: ready
title: "Adjudicate a round, write its record and the fix brief"
owners: []
links:
  - { type: blocked-by, to: ts-0422-jz }
---

## Goal

Build the orchestrator phase.

## Success criteria

- It adjudicates by the pack's stop rules, writes the round record from the pack's template and the fix brief, and
  uses the pack's tally script.
- `record` commits both on the base branch, and nothing else.
- `reviewed_by` names a reviewer that ran.

## Tests

- Fake reports with a known tally; the commit's file list.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 10: Orchard loop end-to-end.
