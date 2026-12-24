---
id: ts-0458-qm
kind: task
status: done
title: "Tell the Desk from the CLI and from a run's agent"
owners: []
links: []
---

## Goal

Classify a caller as the Desk by its process tree (0.2).

## Success criteria

- The Desk, the CLI and a run's agent are told apart over fake process trees. A process with both markers is a run's
  agent.
- A person-only operation from the Desk becomes a Queue confirmation, never an act.
- A marker set by hand in the environment does not make a caller the Desk.

## Tests

- A table of process trees, a reused process id among them.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9e: The Desk.
- Moved up to follow Tracks (owner, 2026-12-23), so it no longer waits for the dogfood.

### Built (2026-12-23)

- `Caller::Desk` in `host/src/auth.rs`: a caller is the Desk when a process that the daemon started as one is in its
  tree. `Desks` keeps each by its pid and `p_uniqueid`, so a reused pid is not the Desk. There is no `COLLIDE_DESK`
  variable: anyone can set one, and the daemon knows what it started. The plan (0.2) says so now.
- A run's agent wins over the Desk, and the Desk over the app, so the result has the least power.
- What the Desk writes is an agent's of no run. A person-only write waits in the Queue for a person.
- The Desk is refused where it would decide what an agent may do (`refuse_agent` in `host/src/daemon.rs`): an answer to
  the Queue, trust, settings, packs, boards and terminals. It is also refused Keep, Fold into, and a write to GitHub
  through `collide`, as a run's agent is. It may start, stop and rewind runs, as the CLI may.
- No process is a Desk until `ts-0459-nj` starts one.
