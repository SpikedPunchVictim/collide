---
id: ts-0383-ud
kind: task
status: active
title: "Test the task flow with a fake Claude"
owners: []
links:
  - { type: blocked-by, to: ts-0372-qr }
---

## Goal

Check the task flow of 0.10 end to end, left by Stage 6d (`ts-0275-yq`, `ts-0285-jp`).

## Success criteria

- A fake run that follows the built-in brief files a question with `options` and `recommended`, and writes `suggest`
  on each follow-up.
- It calls `wait` before `on_end` moves its item to `review`, and the item keeps the wait.

## Tests

- One daemon test; the fake calls the real CLI with the run's token.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
