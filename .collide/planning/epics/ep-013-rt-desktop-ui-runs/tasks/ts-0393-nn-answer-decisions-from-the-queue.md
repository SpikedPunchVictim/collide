---
id: ts-0393-nn
kind: task
status: ready
title: "Answer decisions, human phases and unverified gates from the Queue"
owners: []
links:
  - { type: blocked-by, to: ts-0363-by }
  - { type: blocked-by, to: ts-0367-jn }
---

## Goal

Give each kind of hold its card.

## Success criteria

- A decision's options show with the recommended one first and tagged, Take recommendation, and a number or text asked
  for in place.
- A fake review run at its budget offers Allow N more; Take recommendation and an answer of 2 each reach the decision
  script.
- A `human` phase shows its `show:` list; an unverified gate offers retry, proceed and stop; a failure shows its
  reason and what can be done.

## Tests

- Reducer and view tests per kind; one browser spec on the fake owner per kind.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
