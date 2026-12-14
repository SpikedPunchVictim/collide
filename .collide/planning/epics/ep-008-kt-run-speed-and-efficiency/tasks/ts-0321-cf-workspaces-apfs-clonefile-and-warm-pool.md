---
id: ts-0321-cf
kind: task
status: done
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

### Built

- `host/src/workspace_pool.rs` (exported in `host/src/lib.rs`):
  - `validate_seed_path` & `SeedConfig`: validates declared relative build-artifact paths (refusing absolute paths,
    `..` traversal, NUL bytes, and `.git`).
  - `ensure_template`: creates/resets a trusted base-synced detached template worktree per board guarded by
    `DiskGuard` (`Before::Cache`).
  - `seed_artifacts`: one-way APFS `clonefile` seeding via `CloneTree` with ancestor/target symlink refusal
    (`PoolError::SymlinkRefused`), disk-floor checks, and graceful non-APFS / cross-volume fallback
    (`SeedOutcome::UnsupportedVolume`, never falling back to byte-by-byte copies).
  - `WarmPool`: optional per-board standby pool (`refill`, `checkout` via `git worktree move` + `checkout -b`,
    `available`, `prune_board`) keeping up to `max_slots` clean pre-seeded worktrees ready for instant launch.
- `host/tests/workspace_pool.rs`: 5/5 integration tests passing (real APFS `clonefile` CoW isolation on macOS,
  symlink & traversal refusal, non-APFS graceful fallback, `Before::Cache` disk-floor pause, warm-pool checkout/refill).
