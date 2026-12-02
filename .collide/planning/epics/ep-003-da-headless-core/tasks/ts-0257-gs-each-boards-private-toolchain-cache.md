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
person's own builds (S14 design, inferred). A run can add a dependency once the registry's host is allowed
(`ts-0243-zv`, measured: a crate and a package).

How the cache starts (owner, 2026-12-02, on `ts-0243-zv`'s measurement): a clone of each of the person's caches, one
`clonefile` call per folder; on a volume without clones, empty, filled from the registries; never a plain copy. The
person's caches read-only do not work: pnpm cannot install from them (`ts-0243-zv`, measured), though S15 E4 had seen
`pnpm install --offline` pass read-only.

## Success criteria

- **The folder.** A board's cache is a folder in Collide's data folder, per board id, made when the board's first
  contained run starts and never in a file the repo or the user edits (0.7, "Run guardrail keys": it lives in the data
  folder, not a file). Its path is a real path. The read-deny list of `ts-0249-zx` already excludes Collide's data
  folders; this folder is the run's own allowed exception, as the run's own folder is.
- **The start: a clone** (owner, 2026-12-02). At the board's first contained run, the cache is made as a clone of
  each of the person's caches the board's toolchains use: the cargo registry, the pnpm store, pnpm's metadata cache
  and pnpm's engine store. One `clonefile` call per folder (macOS clones the tree in one call), through the standard
  library or a crate the workspace already has; no new dependency, and no copy file by file (`cp -c` took 420 s for
  the pnpm store). Measured (`ts-0243-zv`): the cargo registry 3.3 s and the pnpm store 143 s, about 0.9 GB of free
  space, about 2.5 minutes once per board; then the offline install took 3 s and a cold `cargo build` 105 s.
- **Without clones.** When `clonefile` is refused (a volume without clones, or a cache on another volume), that
  folder starts empty and fills from the registries: `index.crates.io`, `static.crates.io` and `registry.npmjs.org`,
  allowed by the host card (`ts-0253-et`) or the board's hosts (`ts-0248-nz`). Measured: `cargo fetch` 33 s and
  `pnpm install` 28 s, with no other host asked for. A cache the person does not have starts empty the same way.
- **Never a plain copy** (about 20 GB on the measuring machine), and never the person's caches read-only:
  `pnpm install --offline` failed (exit 255), since the store's index is a SQLite file whose `-wal` and `-shm` files
  must be writable (`ts-0243-zv`, measured).
- **Disk.** Making the cache goes through the disk guard (`DiskGuard`, `disk.floor_gib`; `host/src/file_run.rs`
  `disk_check`) before it clones, so a clone under the floor is a pause, not a full disk.
- **The agent's environment** points each toolchain at the cache: `CARGO_HOME`, `pnpm_config_store_dir`,
  `pnpm_config_cache_dir` and `PNPM_HOME`, each in the board's cache folder (owner, 2026-12-02). pnpm 11 ignores
  `npm_config_store_dir`. The installed pnpm switches to the version the repo pins, and offline that needs the last
  two in the cache, or it waits on Claude's proxy and fails (`ts-0243-zv`, measured). The names and the paths are
  in one table, each with its reason. The person's shared caches are not in the snapshot's `allowWrite`
  (`ts-0249-zx`).
- **The write list** gains the board's cache and pnpm's two lock folders, `/tmp/pnpm-store-operation-locks-<uid>` and
  `/tmp/pnpm-dir-locks-<uid>`, as real paths with their reasons (`ts-0243-zv`, measured; owner, 2026-12-02). E4's
  `_tmp_*` under the person's pnpm home is not needed, since `PNPM_HOME` is in the board's cache. Nothing is allowed
  for Playwright or for tests that list processes or open a terminal: they run in the board's check, outside the
  agent's sandbox (open question 30). Never a whole home folder.
- **A dependency.** With the registry's host allowed (a host card, `ts-0253-et`), a run adds a crate and a package to
  the cache, and the person's caches are unchanged (`ts-0243-zv`, measured on a cache made by hand). This item's
  test is that the write list and environment let the commands reach the cache.
- **Removal.** What happens to a board's cache when the board is removed (`host/src/board_remove.rs`) is not in the
  stage. It is deleted with the board's other data, by exact path, and the removal says so.
- The cache is not under version control and is never in the repo's trust hash.

## Tests

Write these first, in `host/tests/`:

- The cache folder is made under the data folder for a board id, with a real path, and not made twice.
- The start, each by a test double of the filesystem helper or a temp folder: a clone succeeds (on a volume that
  supports it, else the test is skipped with the reason printed); a refused clone leaves that folder empty; a cache
  the person lacks starts empty; no plain copy is made in any case.
- The disk guard: a floor above the free space pauses the run before the clone.
- The snapshot's write list holds the cache folder and pnpm's two lock folders, and no shared-cache path or home
  folder; the agent's environment holds the four toolchain variables pointing at the cache (over fake Claude).
- Board removal deletes the cache by exact path and leaves other boards' (the decision above).
- No test touches the person's real caches: a temp home with fixture caches stands in.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, the write-list bullet of "The snapshot's sandbox settings" and its last clause
  about the private cache; open questions 24 and 30; 0.7 ("Run guardrail keys"). `ts-0243-zv`'s Results, "How a
  board's private toolchain cache starts", are the record for every measurement above. The stage has no success
  criterion for the cache beyond the measurement (a gap in the stage's text); the criteria here are the split's
  (2026-12-02).
- Stage 3f's gates and provisioning use the same cache under the profile (its own item).
- Area: `host` (a new small module beside `workspace.rs`, `file_run.rs`, `board_remove.rs`), the adapter's env table.
