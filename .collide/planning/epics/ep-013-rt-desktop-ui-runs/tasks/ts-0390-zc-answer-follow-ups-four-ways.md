---
id: ts-0390-zc
kind: task
status: done
title: "Answer a run's follow-ups with Keep, Fold, Carry or Dismiss"
owners: []
links:
  - { type: blocked-by, to: ts-0383-ud }
---

## Goal

Complete follow-ups on review (0.10; revision 24). Keep is built.

## Success criteria

- Each answer writes what 0.10's Task flow says. Dismiss asks for a reason and applies without one. The agent's
  suggestion is marked, and several can be answered at once.
- A fold into a live run's task shows the line as added after start.
- A question answered in review can be sent on with Re-prompt with the answer, and the next run's prompt holds it.

## Tests

- Reducer tests per answer; one daemon test over a fake run that files a task and a question.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
- Merged from `run-1798707973665-509` (`c1f6708a`, outcome `closed`, all 3 acceptance criteria `met`).
