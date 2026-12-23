---
id: ts-0479-jm
kind: task
status: ready
title: "Confirm tasks from untrusted authors before they run"
owners: []
links:
  - { type: blocked-by, to: ts-0468-xa }
---

## Goal

Ask before running text from an author the repo does not trust (0.9).

## Success criteria

- Launch, a group and Up next each ask, showing the author and the text; the confirmation covers that version of the
  task only.
- An edit after it asks again. An agent cannot confirm.

## Tests

- Each entry point; the edit between confirm and start.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
