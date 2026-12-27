---
id: ts-0467-ym
kind: task
status: done
title: "Start several tasks in dependency order under a cap"
owners: []
links:
  - { type: blocked-by, to: ts-0361-yk }
---

## Goal

Run a group as one run per task (0.4).

## Success criteria

- Three tasks with dependencies run under a cap of 2, and the dependent starts only once its dependency's `merged
  {commit}` is an ancestor of the line's ref. An open PR does not count.
- Only `ready` tasks start. A cycle is an error that names it.
- Re-prompting one run reuses no other run's workspace name.
- The group goes on after a daemon restart.

## Tests

- Order, readiness, cycle and restart with fakes.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
- Moved up (owner, 2026-12-23) for the one-off workflows of `ts-0499-dk`: it no longer waits for Stage 10's real task or
  for `ts-0372-qr`. A task is started and moved as a single run does it today.

### Built (2026-12-27)

- Added `host/src/group_run.rs` (`GroupTask`, `GroupState`, `GroupItemState`, `GroupError`) with readiness validation, cycle detection naming the stuck tasks, topological launch order, concurrency cap, merged-ancestor gating, and JSON round-trip persistence.
- Wired `group.start`, `group.list`, and `group.advance` RPCs in `core/src/owner/run.rs`, `core/src/owner.rs`, `core/src/schema.rs`, `host/src/daemon.rs` (persisting atomically to `groups.json` under `persist_lock`, reconciling settled running tasks as unmerged when no merge commit is recorded, and starting newly unblocked tasks up to `cap`), and `app/src/owner/methods.ts`.
- Tests: `group_run::tests` (3/3) and `host/tests/group_run.rs` (1/1, 1.09s) passed.
