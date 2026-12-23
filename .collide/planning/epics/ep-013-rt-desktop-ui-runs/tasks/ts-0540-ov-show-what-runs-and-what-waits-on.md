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

- Its button sits left of the project picker, with the count of what waits, and not among one project's pages.
- A section for each open project holds its runs that are not over or wait for review. It folds. A project with nothing
  running says so in one line, and one that cannot be read says why while the others still show.
- A run is one row: its task, status, what it does now, progress through its phases, time, spend and branch, and a badge
  that counts what waits on the person. The badges also show on the section's head, folded or not.
- A run opens in place, with tabs: Needs you, Workflow, Track and Changes. It opens on Needs you when something waits.
  Answering uses the Queue's own controls (`ts-0531-qa`), with no second path. Pause, Stop, a message to the agent and
  Open in Tracks are there too.
- The runs that need the person come first in each section, and "Only what needs you" hides the rest.
- A run that has said nothing for a while is marked as quiet.
- Recent events show last once the Events page exists (`ts-0506-ev`), and nothing stands in for them before.
- It is live, and an update moves neither the focus, the scroll nor an open run.
- It shows what the daemon holds. It has no fixed kinds of work, so a new workflow needs no change here.

## Tests

- Two boards with a running, a waiting and a failed run; an empty board; one that cannot be read; going to a run on the
  other board; a request answered from here leaves the page and that board's Queue.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. `run.list` and `queue.list` already take no board for every board.
- Drawn in `docs/mockups/board.html`, Overview (note 110). Owner, 2026-12-23: runs by project, not what waits on top.
