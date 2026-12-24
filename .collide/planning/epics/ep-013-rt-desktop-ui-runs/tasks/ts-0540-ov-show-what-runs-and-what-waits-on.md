---
id: ts-0540-ov
kind: task
status: done
title: "See every project's runs on one Overview page, and decide there"
owners: []
links:
  - { type: blocked-by, to: ts-0531-qa }
---

## Goal

One page shows what runs and what waits on every open board, and is where a person judges a run (owner, 2026-12-23). It
takes the place of the Tracks and Queue tabs, which `ts-0543-rt` removes once this page does their work.

## Success criteria

- Its button sits left of the project picker with one count of what waits for the person, the same count everywhere. Key
  0 opens it.
- Runs are on the left, in a section for each open project that folds. A run's row has its title on a line of its own,
  then its status, "Build, phase 2 of 3", time and spend, and a badge with what waits. Runs that need the person come
  first. A quiet run is marked, and counted apart.
- The run picked is on the right, its decision first: what to look at, what was asked for, the checks, the cost, the
  changed files and the diff, then Accept, Send back and Discard. A request shows its Allow and Deny (`ts-0531-qa`).
  Every answer uses the Queue's own code, with no second path.
- What waits and belongs to no run (a question, a pack to trust, a write that could not be made) is listed in its
  project's section and opens on the right in the same way. Nothing the Queue shows today is lost.
- "Open the task" slides the task's panel over the page. It follows the run picked, and Escape closes it.
- A project with nothing running says so in a line. One that cannot be read says why, and the others still show.
- An update moves neither the focus, the scroll nor the run picked. An answer goes on to what has waited longest.
- It has no fixed kinds of work: a new workflow needs no change here.

## Tests

- Two boards with a running, a waiting, a quiet and a failed run; an empty board; one that cannot be read.
- A run accepted, sent back and discarded from here; a request answered; an item with no run answered.
- The task's panel over the page, with another run picked and with Escape. Widths 1280, 1000 and 800.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. `run.list` and `queue.list` already take no board for every board.
- Drawn in `docs/mockups/board.html`, Overview. The mock's undo of an answer needs a held answer in the daemon, so it is
  not part of this item. Recent events join the page with `ts-0506-ev`.

### Built (2026-12-23)

- `app/src/overview/`: the sections and their order (`model.ts`), a run's row and the page. The decision is the Queue's
  own card, and the rest is the run's detail that Tracks shows, now in `app/src/runs/RunDetail.tsx`.
- `RunSummary` names the run's board and, for a run that is not over, when its agent last wrote (`last_output_ms`). A
  run that works with no output for 10 minutes is marked as one that may be stuck.
- While the page is shown, a run that starts does not take the place of the one picked.
- Below 1440 wide the tabs drop their second line, so the bar stays on one row at 1280.
- Tested in a browser with the fake owner, and the two fields with the daemon.
