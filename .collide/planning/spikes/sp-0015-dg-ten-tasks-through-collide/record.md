---
id: sp-0015-dg
alias: S18
kind: spike
status: concluded
title: "S18: ten tasks built through Collide, and three of them again without it"
owners: []
links: []
---
# S18: ten tasks built through Collide, and three of them again without it

- **Date:** 2026-12-23 and 2026-12-24
- **Question:** can Collide build its own tasks from start to accept, what gets in the way, and does it cost more or
  less than plain Claude Code?
- **Answer:** all ten were built and accepted. On the three tasks done both ways the cost is the same ($2.69 through
  Collide, $2.71 without). One attempt each shows no saving in tokens; it can show only a large difference.
- **Conditions:** macOS 26.3.1, Claude Code 2.1.357, Sonnet 5.6, `collide/quick`, $2.50 a run, one Mac that also ran
  other builds.
- **Spend:** $10.90 for the ten runs and $2.71 for the comparison, of a $50 cap.

## The ten runs

| Task | Cost |
| --- | --- |
| `ts-0388-ex` | $1.27 |
| `ts-0402-zz` | $1.28 |
| `ts-0403-bm` | $1.06 |
| `ts-0404-rf` | $0.85 |
| `ts-0405-fy` | $1.33 |
| `ts-0495-gm` | $1.34 |
| `ts-0399-wn` | $1.15 |
| `ts-0358-tu` | $1.04 |
| `ts-0350-aq` | $0.78 |
| `ts-0356-kf` | $0.81 |

The cost is the agent's only. Reviewing each run, the full checks and the fixes made after a run are not in it.

## With and without Collide

The plain runs had the same model, start commit, task text, sandbox rules, budget and user settings, and general
builder instructions without Collide's own commands. They had no guard hook and 17 tools in place of 22.

| Task | | Time | Turns | Output tokens | Cache read | Cost |
| --- | --- | --- | --- | --- | --- | --- |
| `ts-0404-rf` | Collide | 4.6 min | 33 | 28,023 | 1.81 M | $0.85 |
| | plain | 9.5 min | 36 | 33,650 | 2.25 M | $1.02 |
| `ts-0356-kf` | Collide | 9.6 min | 33 | 20,485 | 1.63 M | $0.81 |
| | plain | 20.4 min | 36 | 20,919 | 2.19 M | $0.85 |
| `ts-0358-tu` | Collide | 15.7 min | 44 | 26,981 | 2.85 M | $1.04 |
| | plain | 37.6 min | 36 | 23,286 | 2.13 M | $0.84 |

**The times do not show that Collide is faster.** The model worked for 2 to 3.5 minutes in each plain run; the rest
was its own builds and tests, and in `ts-0358-tu` it ran the whole host suite with and without its change. The load on
the Mac was not the same either.

**Quality.** Each plain result passes its format or type checks, lint where it is Rust, and its own unit tests.
- `ts-0404-rf`: alike. One of the four browser tests run on the plain version fails: the test's button name matches two
  buttons. Its agent could not start a browser and said so.
- `ts-0356-kf`: alike. Both left the builder uncalled and both raised that the criteria allow fewer names than 0.5.
- `ts-0358-tu`: Collide's is better. It stores a commit that waits for a busy root with the queued write. The plain one
  waits on a thread, so a daemon that stops loses the commit, and the reason is only in the log. Its agent said both.

## What got in the way

Fixed during the runs: launch faults; `collide start` with a bare id; follow-ups with no content; two status changes
for one move; labels of compound commands; slow Overview titles; diff colours; approvals only in a run's own view, one
of which waited 3 h 41 min (`ts-0531-qa`); "plan could not be checked" cards (`ts-0551-gc`).

Still open:
- The first setup of a project took 3.5 minutes, later ones 5 seconds. A new worktree has no node packages.
- A run's agent cannot run a browser, or a test that needs a socket under `/tmp`. The full checks have to be run
  outside it, and they found faults the run could not.
- Old run folders and the toolchain cache are never cleared; the cache reached 32 GB (`ts-0560-cc`).
- A ref that somebody else moves during a run is blamed on the run.
- Any run's agent can read another run's output, diff and record.
- Accepting a run leaves the task's status and the follow-up files uncommitted.
- A first launch that failed stays in the list. `collide start --help` is an unknown option.
- `run.list` asks for usage once for each run. A long report is cut in `collide runs <run> output`.
- An agent that asks for a screenshot stops for a permission (`ts-0530-sh`).
- Item numbers clash when two checkouts file items (seen between private and shared items).
- macOS checks each new test program at first start, so a full test run can time out for no fault of the code.
