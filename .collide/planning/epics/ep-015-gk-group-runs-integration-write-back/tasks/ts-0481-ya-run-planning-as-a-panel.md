---
id: ts-0481-ya
kind: task
status: ready
title: "Run a spike as a panel, a specialist team or adversaries"
owners: []
links:
  - { type: blocked-by, to: ts-0046-qn }
  - { type: blocked-by, to: ts-0432-ew }
  - { type: blocked-by, to: ts-0364-sb }
---

## Goal

Build the panel, specialist and adversarial spike workflows, with the merge (0.10).

## Success criteria

- A two-instance panel on fixture records gives a merge table whose cases match a hand-made one, a test per row.
- A number that differs between instances becomes a question item, and the run waits until it is resolved.
- The merger phase adds nothing the records do not hold.

## Tests

- The merge script's table; the wait on linked questions.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
