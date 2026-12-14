---
id: ts-0321-cf
kind: task
status: ready
title: "Workspaces: APFS clonefile template worktree and warm standby pool"
owners: []
links:
  - { type: blocked-by, to: ts-0317-qn }
---
## Goal

Eliminate multi-minute cold `node_modules/` installs and `target/` compiles when a new run worktree is created by
maintaining a trusted base-synced template worktree (and optional 1–2 slot warm standby pool) per board and using
one-way APFS `clonefile` copy-on-write for declared ignored build artifact directories.

## Success criteria

- A board can declare ignored artifact paths to seed (e.g., `target/`, `node_modules/`) or inherit them from a stack
  preset (`ts-0329-fw`).
- On macOS APFS, provisioning a new run worktree clones those directories via `clonefile` strictly one-way from the
  trusted base template into the new worktree (never copying back and never sharing mutable build dirs across runs
  or with the user's checkout). Non-APFS volumes fall back gracefully without a slow byte copy.
- Optional warm standby pool keeps 1–2 clean detached worktrees synced near the base ref so launching a run checks
  out `collide/<run>` immediately and refreshes the pool in the background.
- Disk-floor checks (`Before::Cache` / workspace floor) guard template creation and pool sizing.

## Tests

- Unit/integration tests in `host` verifying one-way `clonefile` isolation (mutations in the run worktree never
  affect the template or user checkout), symlink refusal, disk-floor pause, and warm-pool checkout/refill.

## Notes

- Builds on the `CloneTree` pattern already established in `host/src/toolchain_cache.rs`.
- Keeps Collide's containment guarantees intact: templates are refreshed only from trusted base commits, never from
  agent-modified branches.
