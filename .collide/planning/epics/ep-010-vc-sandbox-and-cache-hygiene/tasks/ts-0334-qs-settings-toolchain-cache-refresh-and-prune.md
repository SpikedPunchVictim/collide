---
id: ts-0334-qs
kind: task
status: done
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

### Built

- `host/src/toolchain_cache.rs`:
  - `inspect`: measures per-toolchain allocated bytes (`cargo`, `pnpm-store`, `pnpm-cache`, `pnpm-home`) via
    `workspace::disk_use` plus latest modification timestamps (`BoardCacheStats` / `ToolchainEntryStats`).
  - `refresh`: checks disk floor (`Before::Cache`), refuses when `board_has_live_run` is true, clones into a
    staging directory (`<board>.refreshing`), atomically swaps into place, and cleans up `<board>.old`.
  - `clear`: refuses while a run on the board is active, otherwise removes the board's cache directory cleanly.
- `app/src/settings/CachePanel.tsx` & `app/test/cache-panel.test.tsx`: Settings panel displaying total and
  per-toolchain disk usage with Refresh and Clear buttons disabled during active board runs.
- Verified with `collide-host` `toolchain_cache::hygiene_tests` (1/1), `app/test/cache-panel.test.tsx` +
  `style-scan`, `pnpm typecheck`, and `pnpm check`.
