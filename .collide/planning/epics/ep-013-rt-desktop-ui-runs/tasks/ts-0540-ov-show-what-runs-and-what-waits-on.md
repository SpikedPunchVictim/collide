---
id: ts-0540-ov
kind: task
status: ready
title: "Show what runs and what waits, on every open board"
owners: []
links:
  - { type: blocked-by, to: ts-0531-qa }
---

## Goal

With several boards open, a person has to go to each one to see what its agents are doing and what waits for them (owner,
2026-12-23). An Overview page shows every open board at once.

## Success criteria

- The page has one group per open board, with its code line: its runs that are not over, each with its task, phase, time
  and spend, and the count of its tasks by where they stand. A board with nothing running says so in one line.
- What waits for the person comes first, across all boards, oldest first. Each line names its board. Answering uses the
  Queue's own controls (`ts-0531-qa`), with nothing answered by a second path.
- Recent events across all boards show once the Events page exists (`ts-0506-ev`), and nothing stands in for them before.
- A line opens its run, request or event on its own board.
- It is live. A board that cannot be read says why, and the others still show.
- It shows what the daemon holds. It has no fixed kinds of work, so a new workflow needs no change here.

## Tests

- Two boards with a running, a waiting and a failed run; an empty board; one that cannot be read; going to a run on the
  other board; a request answered from here leaves the page and that board's Queue.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. `run.list` and `queue.list` already take no board for every board.
- Show the owner a picture before it is built.
