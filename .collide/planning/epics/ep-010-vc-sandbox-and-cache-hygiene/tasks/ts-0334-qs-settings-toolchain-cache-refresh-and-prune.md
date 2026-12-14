---
id: ts-0334-qs
kind: task
status: ready
title: "Settings: toolchain cache disk usage, refresh and prune controls"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Prevent per-board private toolchain caches (`<data>/toolchains/<board>/`, built in `host/src/toolchain_cache.rs`)
from silently drifting from the user's host caches or accumulating stale gigabytes across boards by surfacing disk
usage and providing one-click Refresh and Prune controls in Settings.

## Success criteria

- Daemon exposes per-board toolchain cache stats (total allocated bytes, age/last-cloned timestamp, per-toolchain
  breakdown for `cargo` and `pnpm`) via owner RPC.
- Settings shows each board's toolchain cache size and offers two person-only actions:
  - **Refresh from host caches**: re-clones cleanly via `CloneTree` into a temporary folder and atomically swaps it
    in (refused while a run on that board is active);
  - **Prune / Clear**: removes unused/stale cache entries (or clears the board's cache cleanly so it re-clones on
    next run).
- Disk-floor checks still apply before a Refresh.

## Tests

- Host unit tests for cache size measurement, atomic refresh swap, refusal while a board run is live, and clear.
- App Vitest tests for Settings cache usage display and Refresh/Prune controls.

## Notes

- Addresses long-term cache drift and disk growth from `host/src/toolchain_cache.rs` (`ts-0257-gs`, `ts-0260-rt`).
