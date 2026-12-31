---
id: ts-0497-qv
kind: task
status: active
title: "Show the agent's recommendations on the Overview, and take them all with one press"
owners: []
links: []
---

## Goal

A question a run's agent filed is answered on the Overview, with the agent's recommendation in view, and all of them can
be
taken at once (owner, 2026-12-23). Today a question's options and its recommended one are only in the task's drawer: the
Queue shows the run's review and says nothing of what it asked.

## Success criteria

- An open question of a run is on the Overview, under its run's review while there is one and as its own item after. It
  lists its options with the recommended one first, tagged "(Recommended)", and one press answers it.
- The question says why the agent recommends that option. `collide task create` takes the reason, the builder is told to
  give it, and a question filed without one shows none.
- A follow-up shows the answer the agent suggests in the same way.
- "Take every recommendation" lists each question and follow-up with the answer it would get, and one press there gives
  them all. One with no recommendation, or answered since the list was drawn, is left as it is and named.
- It never accepts or discards a run, never answers a permission or network request, and never says yes to a decision
  that needs a reason: those are always one by one.
- Each answer is recorded as the person's, and says that it took the recommendation.

## Tests

- Host: the reason is kept and is shown as text only; one press over several answers each once, and one refused does
  not stop the rest.
- View tests: a question with a recommendation, without one, and with no reason; the list before the press.
- A browser case with a fake agent: a run files two questions and a follow-up, and one press answers all three.

## Notes

- IMPLEMENTATION_PLAN.md: 0.10, 0.11 (the Queue; Take recommendation) and Stage 9a. `ts-0390-zc` builds a follow-up's
  other answers; where an answer is one of those and is not built yet, it is named and left.
- `app/src/drawer/decisions.ts` already reads a question's options and `recommended`. `ts-0491-fd` adds text to items.
- `ts-0393-nn` is the other half: a decision that holds a live run, which needs the workflow engine. This item is the
  questions a run files, and waits for nothing. Whichever is built second uses the first one's card.
