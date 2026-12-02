---
id: ts-0257-gs
kind: task
status: ready
title: "Each board's private toolchain cache"
owners: []
links:
  - { type: blocked-by, to: ts-0256-jw }
---

## Goal

Each board gets a private toolchain cache in Collide's data folder that its runs can write (open question 24, answered
by the owner, 2026-12-02). The person's shared caches stay read-only to runs, so a poisoned entry cannot reach the
person's own builds (S14 design, inferred). A run can add a dependency once the registry's host is allowed.

How the private cache starts is not decided here: `ts-0243-zv` measured the three options, and this item builds the
one it chose. S15 E4 measured a warm `cargo --offline` and `pnpm install --offline` working against read-only caches,
and a crate not yet extracted failing (76 of 400 on that machine), which is what a read-only cache alone would cost.

## Success criteria

- **The folder.** A board's cache is a folder in Collide's data folder, per board id, made when the board's first
  contained run starts and never in a file the repo or the user edits (0.7, "Run guardrail keys": it lives in the data
  folder, not a file). Its path is a real path. The read-deny list of `ts-0249-zx` already excludes Collide's data
  folders; this folder is the run's own allowed exception, as the run's own folder is.
- **The start, by `ts-0243-zv`'s result** (the builder reads it from that item's record):
  - if an APFS clone of the person's cache was measured to work with a disk cost and first-build time the owner
    accepted, the cache starts as a clone (`clonefile`, or the `cp -c` equivalent through the standard library or a
    crate the workspace already has; no new dependency) of each shared cache the board's toolchains use, when the
    volume supports it, and falls back to the next option when it does not;
  - if the person's cache read-only was the measured fallback, the cache starts empty and the toolchains read the
    person's cache read-only as E4 measured, with the crates that are not extracted failing as E4 saw;
  - if empty (cold) was chosen, the cache starts empty and the first build's cost is stated in the launch facts.
  The item states which option it built, the measured disk cost and first-build time it carried from `ts-0243-zv`, and
  what a volume without clone support does.
- **Disk.** Making the cache goes through the disk guard (`DiskGuard`, `disk.floor_gib`; `host/src/file_run.rs`
  `disk_check`) before it copies, so a clone or copy under the floor is a pause, not a full disk.
- **The agent's environment** points each toolchain at the cache: `CARGO_HOME`, the pnpm store, the npm cache and
  the others `ts-0243-zv` found the board's own test commands need, each with its reason. The names and the
  paths are in one table. The person's shared caches are not in the snapshot's `allowWrite` (`ts-0249-zx`).
- **The allowances found by `ts-0243-zv`** for `pnpm test` (E4's two: a `pnpm-store-operation-locks-*` file under the
  run temp or `/tmp`, and a `_tmp_*` under the person's pnpm home) and for `cargo test` and Playwright are in the write
  list as named paths with their reasons, never a whole home folder (open question 30). If `ts-0243-zv` found one cannot
  be
  narrowed, this item stops for the owner.
- **A dependency.** With the registry's host allowed (a host card, `ts-0253-et`), a run adds a crate and a package to
  the cache. The check is `ts-0259-tq`'s; this item's test is that the write list and environment let the commands
  reach the cache.
- **Removal.** What happens to a board's cache when the board is removed (`host/src/board_remove.rs`) is not in the
  stage. It is deleted with the board's other data, by exact path, and the removal says so.
- The cache is not under version control and is never in the repo's trust hash.

## Tests

Write these first, in `host/tests/`:

- The cache folder is made under the data folder for a board id, with a real path, and not made twice.
- Start options, each by a test double of the filesystem helper or a temp folder: clone success (on a volume that
  supports it, else the test is skipped with the reason printed), fall back when clone is refused, and empty.
- The disk guard: a floor above the free space pauses the run before the copy.
- The snapshot's write list holds the cache folder and the named allowances, and no shared-cache path or home
  folder; the agent's environment holds the toolchain variables pointing at the cache (over fake Claude).
- Board removal deletes the cache by exact path and leaves other boards' (the decision above).
- No test touches the person's real caches: a temp home with fixture caches stands in.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, the write-list bullet of "The snapshot's sandbox settings" and its last clause
  about the private cache; open questions 24 and 30; 0.7 ("Run guardrail keys"). The stage has no success criterion for
  the cache beyond the measurement (a gap in the stage's text); the criteria here are the split's (2026-12-02).
- Stage 3f's gates and provisioning use the same cache under the profile (its own item).
- Area: `host` (a new small module beside `workspace.rs`, `file_run.rs`, `board_remove.rs`), the adapter's env table.
