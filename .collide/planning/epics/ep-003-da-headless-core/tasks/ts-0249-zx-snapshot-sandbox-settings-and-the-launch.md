---
id: ts-0249-zx
kind: task
status: done
title: "Snapshot sandbox settings and the launch line"
owners: []
links:
  - { type: blocked-by, to: ts-0248-nz }
  - { type: blocked-by, to: ts-0245-bz }
---

## Goal

The Claude snapshot's `settings.json` and the launch line, for both guard modes of `ts-0246-ft`, so a Claude run is
inside Claude's own sandbox and asks only for what the sandbox cannot answer. Over fake Claude, the files and the
argv are exact; the real behaviour is `ts-0243-zv`'s and `ts-0259-tq`'s.

Today the settings are a constant (`settings()` in `host/src/adapters/claude/snapshot.rs`: `autoMemoryEnabled: false`
and the canary `SessionStart` hook), and `snapshot_files` takes no mode, roots, hosts or hook path. The launch line
(`launch_spec`, `host/src/adapters/claude/launch.rs`) has no `--permission-mode`; only a doc comment mentions it. This
item widens both.

## Success criteria

- **The launch line** carries `--permission-mode default` on every launch, in both modes. It beat a
  `defaultMode: auto` in settings (S15 P3, measured). Collide never passes `auto` or `bypassPermissions` (0.3). A test
  that scans every launch the adapter can build for those two words finds none.
- **The sandbox keys** in both modes: `sandbox.enabled: true`, `sandbox.autoAllowBashIfSandboxed` (contained only),
  `sandbox.allowUnsandboxedCommands: false`, `sandbox.failIfUnavailable: true`. Never `excludedCommands`, which a
  test checks for by name (S15 R2, from its documented meaning). Measured with these keys on 2.1.333 (S15 P4, R4).
- **Writes allowed** (`sandbox.filesystem.allowWrite`): the worktree, the run temp (the agent's environment sets
  `TMPDIR` to it, which Claude overrides for Bash: below), the main checkout's `.git` entries a linked-worktree
  commit needs (`objects`, `refs`, `logs`, `worktrees/<name>`, `packed-refs` and `packed-refs.lock`; S15 P4: commits
  worked, writes to `.git/config` and `.git/hooks/` failed), the board's extra write paths (below), and what
  `ts-0257-gs` adds when it lands (the board's cache and pnpm's two lock folders; until then none). The person's
  shared caches are not in it (open question 24). `refs`, `logs` and `packed-refs` stay whole: Claude's sandbox
  cannot narrow them to the run's own ref, since for a linked worktree it allows writes to the main checkout's `.git`
  on its own, and a deny for the other refs broke the run's own commit (`ts-0243-zv`, measured; open question 36).
  `ts-0258-ue` flags other refs a run moved.
- **Writes denied** (`sandbox.filesystem.denyWrite`): the worktree's `.git` file, and `worktrees/<name>/commondir`,
  `gitdir` and `config.worktree` in the main checkout. Each write was refused, and a commit in the worktree still
  worked (`ts-0243-zv`, measured).
- **Claude's shared temp folder.** Inside the sandbox Claude sets the Bash `TMPDIR` to `/tmp/claude-<uid>` whatever
  the agent's environment says (`CLAUDE_CODE_TMPDIR` did not move it), and that folder holds every session of the
  person's (`ts-0243-zv`, measured). `denyRead` and `denyWrite` both hold `/private/tmp/claude-<uid>/-**`, the other
  sessions' folders, with `<uid>` the daemon's own: that held with the run's Bash working. Never the whole folder: a
  `denyWrite` on it broke every Bash call (measured). What a run leaves directly in that folder is not covered (the
  plan's Risks).
- **The board's extra write paths** (owner, 2026-12-02; open question 30). A per-board key in the settings registry,
  of `ts-0247-vb`'s string-list type, beside `ts-0248-nz`'s board hosts key; the key's name is an item decision. It
  is read from the person's layer only; set in the repo's board file it is refused with a problem naming the key, as
  the run mode and the board's hosts are. It is for a project's fixed `/tmp` folders (Collide's own tests use
  `/tmp/cdt-*`, `/tmp/cda-*`, `/tmp/cdb-*`, `/tmp/lk-*` and `/tmp/clp-*`). Each entry is an absolute path ending in
  `**`, written into `allowWrite` as a real path (the part before the glob resolved: `/tmp/cdt-**` becomes
  `/private/tmp/cdt-**`). An entry that is not absolute or does not end in `**` is refused with a problem naming
  it: `cdt-*` allowed only the folder, and `cdt-*/**` did not help (`ts-0243-zv`, measured). The entries go into
  `allowWrite` only, never into `allowUnixSockets`, which takes folders, not globs; naming `/private/tmp` there
  would open every socket in it, so it is not offered. A test that needs a socket under such a folder runs in the
  board's check, outside the agent's sandbox.
- **Every path is a real path**, resolved with the filesystem (`/tmp` and `/var` are links into `/private`). A test
  builds the plan from a worktree under a temp folder reached through a link and finds the resolved form.
- **The read-deny list** (`sandbox.filesystem.denyRead`, and as `permissions.deny` `Read(...)` rules for the Read
  tool): `~/.ssh`, `~/.aws`, `~/.config/gh`, `~/.config/gcloud`, `~/.netrc`, `~/.git-credentials`, `~/.npmrc`,
  `~/.cargo/credentials.toml`, `~/.docker`, `~/.kube`, `~/.gnupg`, other agents' plain-text logins
  (`~/.codex/auth.json`, opencode's and pi's `auth.json`, goose's `secrets.yaml`; S14 design), `~/.claude.json`,
  other projects' Claude transcripts, browser profiles, Collide's config and data folders except the run's own, the
  owner's CLI token file, and other worktrees (with the run's own worktree re-allowed through `allowRead`). The
  person's `~/.gitconfig` is not in it: git exits 128 without it (S15 E8, measured). The list is one table in the
  adapter, each row with its reason; the home is the person's real home as the daemon knows it.
- **`permissions.allow`**: `["Bash"]` and allow rules for Edit and Write in the worktree in `contained`; neither in
  `ask everything`, where each edit asks too (owner, 2026-12-02; open question 37). In both modes, a deny rule for
  Edit and Write on the worktree's `.git` file. The app's line for `ask everything` (`guardModeWords` in
  `app/src/loop/guard.ts`, "Every command asks first.") says edits ask too. `ts-0243-zv` measured the path
  check: a Write inside went through unasked, one through a link out of the worktree was refused by Claude, one to
  a `..` path out of it asked, and one to the `.git` file was denied (open question 34). A person's own ask rule
  still asks beside `allow: ["Bash"]` (measured; open question 28). The existing `Bash(collide:*)` allow in the
  launch line is unchanged.
- **The network list** (`sandbox.network.allowedDomains`) holds the pack's and the board's hosts and nothing else.
  The model's host is not on it: a Bash call to it raised a host card (`ts-0243-zv`, measured), and the `claude`
  process reaches it outside the sandbox. The list is the one `ts-0248-nz` resolves for the run; a host on it is
  reached unasked, any other host is asked for.
- **Local sockets.** `sandbox.network.allowLocalBinding: true`: Vitest specs listen on `127.0.0.1`, which fails with
  `listen EPERM` without it. `sandbox.network.allowUnixSockets` names the daemon socket's path, so `collide` works
  from the agent's Bash, and the run temp folder. Measured (`ts-0243-zv`): a socket with no allowance failed with
  `EPERM`; a socket path named there answered, and so did a socket in a named folder.
- **The hook entry**: a `PreToolUse` hook for the `Bash` tool running `ts-0245-bz`'s program by absolute path, with
  `"onFailure": "block"` on the entry. Without it, a program that was missing, crashed or hung past its timeout let
  the call through; with it, all three refused the call (`ts-0243-zv`, measured on 2.1.334; open question 35). The
  vendored schema (`host/tests/adapters/claude/fixtures/claude-code-settings.schema.json`) has no `onFailure` key,
  and its `hookCommand` takes no other keys, so this item adds the key there with that measurement as the reason.
  The path is `collide-guard` beside the daemon's own binary (`guard_beside` in `host/src/guard_hook.rs`,
  `ts-0245-bz`). The entry's `timeout` is 10 seconds or more: the program answers in milliseconds, and a loaded
  machine must not turn a slow start into a refused call.
- The canary `SessionStart` hook stays. The settings validate against the vendored schema: the golden file is
  rewritten for each mode (two golden files), `settings_golden` compares both, and `packages/claude-contract`'s ajv
  test validates both and still fails on a file the schema rejects.
- `snapshot_files` and `LaunchRequest` take the plan as one value (the mode, the real paths, the hosts, the hook
  path); `file_run.rs` builds it where it builds the request today. No other caller changes behaviour.

## Tests

Write these first, in `host/tests/adapters/claude/` (the existing `snapshot.rs`, `settings_schema.rs`) over fake Claude
and in `host/tests/` for the `file_run` wiring:

- Launch: `--permission-mode default` is on the line in both modes; neither `auto` nor `bypassPermissions` appears.
- Contained snapshot: the sandbox keys, `allow: ["Bash"]`, the hook entry with `"onFailure": "block"`, the write
  list, the write denials, the temp-folder denials and the read-deny list as real paths (a table test over the rows,
  each path asserted), `allowLocalBinding: true`, and `allowUnixSockets` holding the daemon socket and the run temp.
- Ask-everything snapshot: the sandbox keys without `autoAllowBashIfSandboxed`, no `allow: ["Bash"]`, no Edit or
  Write allow rule, the hook entry still present.
- Contained only: the Edit and Write allow rules for the worktree. Both modes: the deny rule for its `.git` file.
- `excludedCommands` is absent from both.
- The board's extra write paths: an entry reached through a link is written resolved; an entry that is not absolute
  or does not end in `**` is refused, naming it; the key set in the repo's board file is refused, naming the key; no
  entry appears in `allowUnixSockets`.
- Both golden files match what the adapter writes, and the contract package's ajv test passes on them.
- `file_run`: a prompt run launched in each mode writes the matching snapshot into the run's snapshot folder and
  passes the matching argv (the fake Claude records its argv, as `host/tests/adapters/claude/fake.rs` does).
- The path check on the Read-deny rows: one test that every row is absolute and contains no `~`.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The snapshot's sandbox settings", "The read-deny list",
  "`permissions.allow: [\"Bash\"]`", "`--permission-mode default`" and the first criterion; 0.3; 0.7; open questions
  24, 25, 28, 30, 34, 35, 36, 37.
- `ts-0243-zv`'s Results are the record for every "measured" above (Claude Code 2.1.334).
- Measured facts to carry: S15 R4a, 0 asks in 6 of 6 runs; R1 and R4a medians, 7 Bash asks with the sandbox off, 3 on,
  4 on with `acceptEdits`; R2, `allow: ["Bash"]` silenced all five classes tested and the sandbox still stopped a write
  outside, a push and an unlisted host; E3 and P6, Seatbelt cannot nest, and Claude's sandbox fails to start under
  Collide's own profile (Stage 3f owns that).
- The person's own settings (their allow rules, `defaultMode`, hooks and secret-shaped `env` names) are
  `ts-0256-jw`'s: it flags them in the preview and blanks the names in the snapshot's `env`.
- The vendored schema also has `sandbox.credentials` (files and `envVars`, from 2.1.187); the plan does not use it.
  A later item may, if the owner wants Claude to hide more than the scrub does.
- Run mode is read, not decided, here: `ts-0246-ft` decides it.
- Area: `host/src/adapters/claude/{snapshot,launch}.rs`, `core/src/adapter.rs` (`LaunchRequest`),
  `host/src/file_run.rs`, the settings registry (the extra write paths key, where `ts-0248-nz` put the board hosts
  key), the fixtures and `packages/claude-contract`.

### Built

- The plan value: `core/src/sandbox_plan.rs` (new) holds `SandboxPlan`: mode, worktree, the main `.git` and the
  worktree's name, the run's temp folder, the extra write paths, the hosts, the guard program, the daemon socket, the
  home, the user id, and the data, workspaces and run folders and the token file. Every path in it is a real path.
  `LaunchRequest` (`core/src/adapter.rs`) gained `sandbox: SandboxPlan`, so `snapshot_files` and `launch` take the plan
  as one value; `sample_sandbox_plan()` is in `core/src/testing`.
- The plan builder: `host/src/sandbox_plan.rs` (new). `build(&PlanInputs)` resolves every path with `real_path` (the
  longest existing ancestor through `canonicalize`, then the rest joined on; a link in a path is followed), splits
  `<main>/.git/worktrees/<name>` and refuses any other shape, and resolves each write path before its glob.
  `read_write_paths(home, board)` reads the person's two files only and never a repo file.
- The key: `run.write_paths` (`core/src/run_write_paths.rs`, `core/src/settings_registry.rs`): a string list, per
  person, no default, refused in the repo's board file naming the key (`repo_file_refusals`). `check_write_path`
  refuses an entry that is empty, not absolute, not ending in `**`, with another `*`, with a `..`, or `/**`. The
  message names the entry. `SettingsError::BadWritePath` carries it. `pnpm gen` was run (`schemas/ConfigFile.*`,
  `packages/pack-sdk/src/generated/ConfigFile.*`).
- The settings: `host/src/adapters/claude/sandbox_settings.rs` (new), `sandbox_settings(plan)`, called by `settings()`
  in `snapshot.rs`. Both modes get: `sandbox.enabled`, `allowUnsandboxedCommands: false`, `failIfUnavailable: true`,
  `autoAllowBashIfSandboxed` (true in `contained`, an explicit false in `ask_everything`, because Claude's own default
  is true), the write list, the write denials, the read-deny list, `allowRead` for what the run must still read,
  `allowedDomains` from the plan's hosts, `allowLocalBinding: true`, `allowUnixSockets` of the daemon socket and the
  run temp, the `Edit` and `Write` denials for the worktree's `.git` file, and the `PreToolUse` hook on `Bash` with
  `onFailure: "block"` and a 30 s timeout. `contained` alone adds `permissions.allow` of `Bash` and `Edit`/`Write`
  for the worktree. `excludedCommands` is in neither. The read-deny list is `HOME_ROWS` (30 rows, each with a reason)
  made real under the plan's home, then the data folder, the workspaces folder when it is outside it, and the token
  file; the other sessions' temp glob is denied for reads and writes (never the whole `claude-<uid>` folder).
- The launch line: `FIXED_ARGV` in `launch.rs` carries `--permission-mode default` on every launch.
- The daemon: `DaemonOptions.guard_exe` (default: `collide-guard` beside the daemon's own binary) and
  `FileRunConfig.{daemon_socket, token_file, guard_exe}`. `FileRunConfig::sandbox_plan` in `file_run.rs` makes
  `<run folder>/tmp` (mode 0700), reads the write paths for the run's board and builds the plan; `TMPDIR` in the
  run's environment is that folder. A bad write path refuses the start naming the key.
- The vendored schema got an `onFailure` property on the first `hookCommand` shape; its source note says so and has
  the new size and SHA-256. Goldens: `generated-settings.contained.golden.json` and
  `generated-settings.ask-everything.golden.json` replace the single golden. They are written from a plan over a temp
  tree with that tree's path as `/golden` and the user id as 501, so they are the same on every machine.
  `settings_golden` compares both; `packages/claude-contract/test/settings-schema.test.ts` validates both and still
  refuses three bad files (one with `onFailure: "ignore"`).
- The app: `guardModeWords` in `app/src/loop/guard.ts` says "Every command and every edit asks first." for
  `ask_everything`; `app/test/loop-view.test.tsx` and `app/browser/fake-guard.spec.ts` follow.
- Tests: `host/tests/adapters/claude/sandbox_settings.rs` (35 tests: launch mode, the auto and bypass scan over
  every launch the adapter builds and the ask spec, both snapshots, the Read-deny table over `HOME_ROWS` with a linked
  home folder, absolute and no `~`, write paths through a link, none in `allowUnixSockets`, and four daemon tests:
  `a_prompt_run_in_each_mode_writes_the_matching_snapshot_and_passes_permission_mode_default`, the run's own temp and
  guard paths, write paths from the board file, a bad write path), `host/tests/sandbox_plan.rs` (13),
  `core/tests/run_write_paths.rs`, two tests in `host/tests/config_get.rs`, and the key added to the registry tests.
  Changed: `instructions::none_is_the_line_of_ts_0104_gx...` (the pinned line gains the mode) and
  `settings_schema.rs`.
- Seen red at runtime, each by a temporary change to the code that was then restored (the goldens were rewritten by
  the `settings_golden` run and regenerated after):
  - no `--permission-mode`: `the_launch_line_carries_permission_mode_default_in_both_modes`, the instructions line
    test, and the daemon test;
  - `onFailure` not `block`: `both_modes_run_the_guard_on_bash_calls_and_block_when_it_fails`, the golden, the daemon
    test;
  - `ask_everything` auto-allowing Bash: `ask_everything_keeps_the_sandbox_and_does_not_auto_allow_bash`, the golden;
  - `ask_everything` with the allow rules: `ask_everything_allows_neither_bash_nor_edit_nor_write`;
  - `excludedCommands` present: `excluded_commands_is_in_neither_mode`;
  - write paths in the sockets: `an_extra_write_path_is_never_a_unix_socket_entry`;
  - paths not resolved through links: 12 tests in `sandbox_settings.rs`, among them
    `an_extra_write_path_reached_through_a_link_is_written_resolved`;
  - a row renamed: `the_rows_name_what_the_person_asked_for_and_leave_gitconfig_out`.
  The tests of the new key's syntax (`core/tests/run_write_paths.rs`) were written after the code and not seen red.

### Decisions for the owner

- The key name `run.write_paths` (the item left it open). Alternative: `sandbox.write_paths`. Recommend keeping it: it
  sits beside `run.hosts` and `run.guard_mode`.
- Entry syntax: absolute, ending in `**`, no other `*`, no `..`, not `/**`; the folder before the glob is resolved
  through links. `cdt-*/**` was measured not to work, so it is refused, with the working form in the message.
- The run temp folder is `<run folder>/tmp`, made 0700 by the daemon, with `TMPDIR` set to it. The item named a run
  temp but nothing made one. Alternative: Claude's own `claude-<uid>` folder, which is shared. Recommend keeping.
- `ask_everything` writes `autoAllowBashIfSandboxed: false` explicitly. Leaving it out would auto-allow Bash.
- `Read(...)` permission rules cannot carve out an exception, so the two rows that hold something the run still reads
  (the data folder, `~/.claude/projects`) have only the sandbox's `denyRead` plus `allowRead`; every other row has both.
  Gap: Claude's own Read tool can read inside those two folders; the run's own transcript folder and the daemon socket
  are what `allowRead` gives back. Recommend `ts-0259-tq` tries the Read tool on both.
- The `allowRead` entries (the run's own transcript folder, from the worktree path with each non-alphanumeric
  character as `-`; the socket; the run folder) were inferred, not measured. Same recommendation.
- The hook program is named by its absolute path from `guard_beside(current_exe)`, not checked for existence: a missing
  program fails closed under `onFailure: block`. Alternative: refuse the start when it is absent. Recommend that, in
  `ts-0259-tq`'s real runs, once the packaged layout is settled.
- The app line says edits ask too, and so does the untrusted-author reason (`UNTRUSTED_AUTHOR_REASON` in
  `core/src/guard_mode.rs`, and the app's fallback for it), changed in this item by the coordinator at review.
- Plan text: nothing proposed beyond the key name above.

### Not done, by design

- Real behaviour of any of these settings: `ts-0259-tq` (real runs) and `ts-0243-zv`'s Results.
- The person's own settings in the snapshot (allow rules, `defaultMode`, hooks, secret-shaped `env`): `ts-0256-jw`.
- The preview of the extra write paths in the run's start card, and any app field for the key: later items of Stage 3e.
- Claude's sandbox under Collide's own sandbox profile: Stage 3f.
