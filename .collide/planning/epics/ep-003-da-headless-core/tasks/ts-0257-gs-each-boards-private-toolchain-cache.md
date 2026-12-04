---
id: ts-0257-gs
kind: task
status: ready
title: "Each board's private toolchain cache"
owners: []
links:
  - { type: blocked-by, to: ts-0253-et }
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

### Built

- The module: `host/src/toolchain_cache.rs`. One table, `ROWS` (4 rows): the variable, the folder under the board's
  cache, where the clone lands in it, and the reason. `CARGO_HOME` is `cargo` (the clone lands at `cargo/registry`, so
  the person's `bin` and `credentials.toml` are never cloned); `pnpm_config_store_dir` is `pnpm-store`;
  `pnpm_config_cache_dir` is `pnpm-cache`; `PNPM_HOME` is `pnpm-home` (the clone lands at
  `pnpm-home/package-manager-store`).
  `LOCK_ROWS` and `lock_folders(uid)` name pnpm's two lock folders with their reasons; `environment(cache)` gives the
  four variables.
- The folder: `cache_path(data_dir, board)` is `<data folder>/toolchains/<board>`, refused for a board id that is not a
  safe token. `ensure(...)` makes it (mode 0700) as a real path (`sandbox_plan::real_path`), and a folder that is
  there is never made again or cloned over. It returns the folders it made, each `Cloned` or `Empty(why)`.
- The start: `CloneTree` has one method, `clone_tree(from, to)`, with no copy behind it. `SystemClone` calls
  `libc::clonefile` once per folder (macOS; the workspace's own `libc` has it, no new dependency) and refuses on any
  other platform. A refusal or a missing source of the person's leaves that folder empty. `PersonCaches` finds the
  person's caches from the base environment's variables (`CARGO_HOME`, `PNPM_HOME`, `pnpm_config_store_dir`,
  `npm_config_store_dir`, `pnpm_config_cache_dir`, `XDG_*`), taken only when absolute, else the tool's default under the
  home.
- The disk guard: `Before::Cache` in `host/src/disk.rs` ("Paused: not enough disk space to make the board's toolchain
  cache"). `ensure` reads the floor on the cache's volume before it makes the first folder.
- The plan: `SandboxPlan.toolchain: Option<ToolchainWrites { cache, lock_folders }>` in `core/src/sandbox_plan.rs`;
  `PlanInputs.toolchain_cache` and `build` in `host/src/sandbox_plan.rs` resolve both. `sandbox_settings` adds the
  cache and the two lock folders to `allowWrite` (before the board's extra paths) and the cache to `allowRead`, which
  keeps the data folder's read-deny row from hiding it. No home or shared-cache path is added.
- The run: `FileRuns::board_cache` in `host/src/file_run.rs` makes the cache for a run with a board, in `launch` before
  the phase's own floor check (a pause leaves the run as a workspace pause does, and Resume comes back to it) and in
  `start_attempt` (a no-op after the first). The four variables are set in the agent's environment after the scrub,
  as `TMPDIR` is. A run with no board (`run.start_file`) has no cache and no variables. A refused cache refuses the
  phase naming "the board's toolchain cache".
- The helper's wiring: `FileRunConfig.cache_clone` and `DaemonOptions.cache_clone`. `DaemonOptions::new` gives
  `NoClone` (every folder starts empty), so no test's daemon clones what may be the person's caches; the daemon
  binary sets `toolchain_cache::clone_for_root`, which is `SystemClone` only when `COLLIDE_DAEMON_ROOT` is not set (as
  the keychain and the published-version fetch).
- Removal: `board.remove` (`board_remove` in `host/src/daemon.rs`) deletes `toolchains/<board>` by its exact path
  through `toolchain_cache::remove`, before the board is hidden, and logs it. A cache that cannot be deleted refuses
  the call and leaves the board listed. The doc comment of the method says so. The cache is a copy that opening the
  board again makes anew, as the corpus cache is.
- Not under version control: the folder is in the data folder, no repo file names it, and nothing here touches the
  trust hash.
- Tests: `host/tests/toolchain_cache.rs` (18), `host/tests/adapters/claude/toolchain_cache.rs` (7: through the daemon
  with the helper double), one each in `host/tests/sandbox_plan.rs` and
  `host/tests/adapters/claude/sandbox_settings.rs`, two in `host/tests/board_remove.rs`. The double is
  `host/tests/common/cache_clone.rs`; it records calls and copies nothing. Every daemon test has a login shell of
  `env -i` and a temp home, so the person's caches are the fixture's.
  `a_real_clone_shares_the_files_and_leaves_the_persons_cache_alone` clones for real in a temp root and prints
  "skipped" with the reason on a volume without clones (it ran here, on APFS).
- Seen red at runtime, each by a temporary change to the code that was then restored:
  - no clone tried: the clone tests (`a_clone_is_one_call_for_each_of_the_four_caches_landing_where_the_table_says`,
    `a_real_clone_shares_the_files_and_leaves_the_persons_cache_alone`, and the daemon test
    `the_first_run_clones_each_of_the_persons_caches_once_and_a_second_run_clones_nothing`);
  - a plain copy when a clone is refused: `no_plain_copy_is_made_when_every_clone_is_refused`,
    `a_refused_clone_leaves_that_folder_empty_and_the_others_cloned`,
    `a_refused_clone_still_starts_the_run_with_empty_folders`;
  - no disk check: `a_floor_above_the_free_space_pauses_before_anything_is_made_or_cloned` and the daemon's pause test;
  - no variables: `the_environment_names_the_four_toolchain_variables_each_in_the_cache` and the daemon's
    `the_agents_environment_names_the_four_toolchain_variables_in_the_boards_cache`;
  - no lock folders in `allowWrite`, and no cache in `allowRead`: the plan-level test in `sandbox_settings.rs` and
    `the_snapshots_write_list_holds_the_cache_and_pnpms_lock_folders_and_nothing_of_the_persons`;
  - removal deleting nothing, and deleting every board's: the module's removal test and the `board_remove` test;
  - made twice: `the_cache_is_not_made_twice_and_what_a_run_added_stays`, `a_cache_that_is_there_needs_no_free_space`.
  Not seen red: the lookups of `PersonCaches` (written after the code), the refusal of an unsafe board id, and the
  daemon test of a cache that cannot be made.

### Decisions for the owner

- Where the person's caches are read from: the base environment (what their login shell sets) and the home the daemon
  was given, not the daemon's own process environment (a launchd daemon's is bare). Alternative: the process
  environment, as the item's input says. Recommendation: the base environment.
- The names of the four folders in the person's home are the tools' defaults (macOS: `~/Library/pnpm/store`,
  `~/Library/Caches/pnpm`, `~/.cargo/registry`). The builder guessed pnpm's engine store as `<PNPM_HOME>/.tools`; in
  review the coordinating agent listed the folder names of `~/Library/pnpm` on the measuring machine (pnpm 11.17):
  `bin`, `global`, `package-manager-store` (441 MB, the 0.4 GB engine store of `ts-0243-zv`) and `store`, and no
  `.tools`. The row and `PersonCaches::source` now name `package-manager-store`. `npm_config_store_dir` is no longer
  read as the person's store, since pnpm 11 ignores it (`ts-0243-zv`, measured). A store set in an `.npmrc` is not
  read (the file is a read-deny row).
- A cache is made for both guard modes (`ask_everything` keeps the sandbox), and for a run with a board only. A
  `run.start_file` run has no board, so it has no private cache and its toolchains see the person's (read-only to
  the sandbox). Alternative: a cache for each repository. Recommendation: leave it until a file run needs a build.
- `CARGO_HOME` is the board's, so the person's `~/.cargo/config.toml` (a mirror, a linker) does not apply to a run.
  Alternative: copy that file in (a plain copy of one small file). Recommendation: wait for someone to need it.
- Board removal deletes the cache, though `board.remove` otherwise keeps a board's data. Reason: it is a copy that
  costs about 0.9 GB here, and opening the folder again makes it anew (one more wait of about 2.5 minutes).
- A cache that was made empty on a volume without clones stays empty; it is not cloned later when a clone would work.
  A crash between the two steps of a folder with a nested clone (`cargo`, `pnpm-home`) leaves that folder empty as
  well. Alternative: a marker file that says the clone finished. Recommendation: keep it simple; deleting the folder
  (or removing the board) starts it again.

### Not done, by design

- Stage 3f's gates and provisioning under the profile use the same cache in their own item.
- The host card that allows the registries' hosts for an empty start is `ts-0253-et` and `ts-0254-dc`'s.
- The real runs (a crate and a package added in a run, the person's caches unchanged) are `ts-0259-tq`'s; this item's
  tests show that the write list and environment reach the cache.

### Review (coordinating agent, 2026-12-03)

- pnpm's engine store is `<PNPM_HOME>/package-manager-store`, not the guessed `.tools` (see the folder note above);
  the two lookup tests were red with the measured name before the fix.
- A pnpm lock folder in the shared temp folder that is a link is refused (`real_lock_folder`), so the write list
  never follows a link another user made there to a folder of the person's. Tests: a link is refused; a missing
  folder and a real one are their real paths.
- Open, not fixed here: the cache is made inside `run.start`, and the daemon answers one connection's requests one at
  a time, so the board's first contained run holds the window's other calls for the clone (the pnpm store took
  143 s in `ts-0243-zv`). Read from the code with that measured time; not run end to end. It goes to the owner.
  Filed as `ts-0260-rt` (owner, 2026-12-04: make the cache in the background).
