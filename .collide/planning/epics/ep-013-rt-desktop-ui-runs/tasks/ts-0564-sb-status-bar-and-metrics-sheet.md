---
id: ts-0564-sb
kind: task
status: active
title: "A status bar on every page, with a metrics sheet that rises from it"
owners: []
links: []
---

## Goal

A person sees the computer's CPU and RAM, and what else matters while they work, from any page, and opens the detail over
that page without leaving it (owner, 2026-12-26).

## Success criteria

- A bar at the foot of every page, Settings too, shows: agents working and waiting, the branch with what is not pushed,
  CPU, RAM, free disk, open ports, today's cost and the tightest limit. The person chooses which, and the choice is kept.
- A click on an item raises a sheet over the page, with This computer, Branches and Usage. The same item, Escape, or a
  click outside closes it. The page under it keeps its place, its open task panel and what was typed.
- This computer shows five minutes of CPU and RAM, the runs' share apart from the rest, and then each run with its CPU,
  memory and work copy, and a button that shows the run.
- Nearly full memory turns the bar's figure orange and names the run that holds most of it.
- A warning has an icon and words, not colour alone, and is announced once as a sentence. Moving figures are never
  announced. Tabbing out of the sheet closes it, so focus is never on a control it covers.
- Ports list the servers that runs started. Branches lists each open project's own checkout.
- A narrow window drops items in a fixed order, and never CPU, RAM, agents or the limit.
- The sampling costs under 0.5% of one core, and slows down when no window is in front.
- A figure that cannot be read is said to be missing, never shown as zero.

## Tests

- The shares, the order of dropping and the nearly full rule, as plain functions. A fake sampler feeds the bar.
- One browser case: open over a page with a task panel, switch tab, close by each way, reload and keep the choice.

## Notes

- `host/src/sampler.rs` names the sources and has the tick. Its resource functions were planned for Stage 13: this task
  brings the process tree forward, and needs whole-computer CPU and memory too, on macOS, Windows and Linux.
- The Usage tab is `ts-0562-us`. Until it is built, the bar leaves out cost and the sheet has two tabs.
- Drawn in `docs/mockups/board.html`, note 112.

### Progress (2026-12-27)

- Added pure status-bar logic in `app/src/frame/status-bar.ts` (`formatMetric`, `splitShare`, `visibleStatusItems`, `memoryWarning`, `PINNED_STATUS_ITEMS`, `STATUS_DROP_ORDER`) with unit tests in `app/test/status-bar.test.ts`.
- Remaining: OS CPU/RAM/process-tree sampling in `host/src/sampler.rs`, footer `StatusBar` component + rising metrics sheet (This computer / Branches), preference persistence, and browser spec.
