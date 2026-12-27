---
id: ts-0320-zv
kind: task
status: done
title: "Owner dogfood: run 10 real Collide tasks through the Milestone B vertical slice"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Dogfood Collide by running at least 10 real Collide build tasks from `.collide/planning/` end-to-end through the
Milestone B vertical slice (`3f → 7 → 8 → minimal 9a/9b`), measuring real wall-clock times, token/cache costs, and
Queue friction to guide prioritization of `ep-008-kt`, `ep-009-pm`, and `ep-010-vc`.

## Success criteria

- At least 10 real tasks launched from the desktop app have completed through `collide/quick` or `collide/review`
  and landed via Accept + `record`.
- Measured timings (worktree setup, build/check duration, phase TTFT, review loop rounds, total wall clock) and
  token/cache breakdowns are recorded in a spike or notes ledger.
- Follow-on optimization and UX tasks in `ep-008-kt`, `ep-009-pm`, and `ep-010-vc` are re-ranked based on the
  measured bottlenecks.

## Tests

- Owner dogfood ledger with recorded measurements and pass/fail observations for each run.

## Notes

- Owner-run checkpoint before expanding into full Stage 9c–9e, Stage 10, or Stage 11.

### Done (2026-12-27)

- Closed by owner confirmation. Results are recorded in `.collide/planning/spikes/sp-0015-dg-ten-tasks-through-collide/record.md`.

### How to keep the ledger

- `pnpm dogfood --since <yyyy-mm-dd>` prints one row for each run since that day, as markdown: how it ended, wall clock,
  setup, phases, work, waits, cost, tokens, cache and cold returns. It reads the daemon's store read-only and starts no
  daemon. Paste the rows into a record under `.collide/planning/spikes/`.
- The person fills in the last two columns, "Accepted?" and "What was awkward".
- Not in the store as a figure of its own, so not in the table: the time to the first token, the time of each build or
  check, and how long a finished run waited in the Queue for its review.
- The table is of every board of the daemon, so a run of another repository shows too.

### Which workflow to use

- `collide/review` does no separate review yet: it runs one build phase whose prompt asks the agent to check its own
  work (read in the code, 2026-12-23). `ts-0361-yk` and `ts-0363-by` make it real. Until then a run under either name
  measures one build phase, and no review rounds can be measured.

### Ten candidate tasks

Small enough for one run each, and useful whatever the dogfood finds. In this order, because three wait for an earlier
one:

- `ts-0388-ex`: Start a fresh session from a handoff note when the cache is cold.
- `ts-0402-zz`: Show an agent's output live, and page back through it.
- `ts-0403-bm`: Read a run's tool calls with their times.
- `ts-0404-rf`: Draw the tool-call time breakdown.
- `ts-0405-fy`: Draw live runs as phase tracks.
- `ts-0495-gm`: Ease the graph's highlight from one task to the next.
- `ts-0399-wn`: Connect rewind to a run's checkpoints.
- `ts-0358-tu`: Finish `record`: the busy root, the wait and the exact files.
- `ts-0350-aq`: Load the rest of `pack.yaml`, with namespaced names.
- `ts-0356-kf`: Build a hook's and a phase's environment from validated templates.

The owner moved Tracks to the front on 2026-12-23. `ts-0398-tb` and `ts-0415-he` left the ten and stay in the queue.
