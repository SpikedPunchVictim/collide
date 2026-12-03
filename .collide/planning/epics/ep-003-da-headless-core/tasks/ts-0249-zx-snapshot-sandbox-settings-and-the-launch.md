---
id: ts-0249-zx
kind: task
status: ready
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
