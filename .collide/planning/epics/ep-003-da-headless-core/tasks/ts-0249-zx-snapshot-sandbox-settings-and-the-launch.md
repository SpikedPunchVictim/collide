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
- **Writes allowed** (`sandbox.filesystem.allowWrite`): the worktree, the run temp (with `TMPDIR` set to it in the
  agent's environment), the main checkout's `.git` entries a linked-worktree commit needs (`objects`, `refs`, `logs`,
  `worktrees/<name>`, `packed-refs` and `packed-refs.lock`; S15 P4: commits worked, writes to `.git/config` and
  `.git/hooks/` failed), and the board's private cache folder if `ts-0257-gs` has landed (until then none). The
  person's shared caches are not in it (open question 24). Branches on `ts-0243-zv`: `refs` and `logs` narrow to the
  run's own ref and reflog if it found that holds; otherwise the whole entries stay and `ts-0258-ue` is built. A
  `denyWrite` for the worktree's `.git` file and the `commondir`, `gitdir` and `config.worktree` entries is written
  if `ts-0243-zv` found it holds with commits working; otherwise it is not.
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
- **`permissions.allow`**: `["Bash"]` in `contained`; none in `ask everything` (open question 37). Edit and Write
  allow rules for the worktree only if `ts-0243-zv` found the path check holds against links, `..` and the `.git`
  file, with the worktree's `.git` file denied; otherwise none, and a line in this item's Notes says they ask
  (S15 P4: 20 Edit asks in 12 runs). The existing `Bash(collide:*)` allow in the launch line is unchanged.
- **The network list** (`sandbox.network.allowedDomains`) holds the pack's and the board's hosts and nothing else.
  The model's host is not on it: the `claude` process reaches that outside the sandbox (inferred: the sandbox wraps
  Bash only). The list is the one `ts-0248-nz` resolves for the run; a host on it is reached unasked, any
  other host is asked for.
- **The hook entry**: a `PreToolUse` hook for the `Bash` tool running `ts-0245-bz`'s program by absolute path, with
  `onFailure: "block"` only if `ts-0243-zv` found Claude takes it and it holds. The path comes from the daemon's own
  install folder.
- The canary `SessionStart` hook stays. The settings validate against the vendored schema: the golden file is
  rewritten for each mode (two golden files), `settings_golden` compares both, and `packages/claude-contract`'s ajv
  test validates both and still fails on a file the schema rejects.
- `snapshot_files` and `LaunchRequest` take the plan as one value (the mode, the real paths, the hosts, the hook
  path); `file_run.rs` builds it where it builds the request today. No other caller changes behaviour.

## Tests

Write these first, in `host/tests/adapters/claude/` (the existing `snapshot.rs`, `settings_schema.rs`) over fake Claude
and in `host/tests/` for the `file_run` wiring:

- Launch: `--permission-mode default` is on the line in both modes; neither `auto` nor `bypassPermissions` appears.
- Contained snapshot: the sandbox keys, `allow: ["Bash"]`, the hook entry, the write list and the read-deny list as
  real paths (a table test over the rows, each path asserted).
- Ask-everything snapshot: the sandbox keys without `autoAllowBashIfSandboxed`, no `allow: ["Bash"]`, the hook entry
  still present.
- `excludedCommands` is absent from both.
- Both golden files match what the adapter writes, and the contract package's ajv test passes on them.
- `file_run`: a prompt run launched in each mode writes the matching snapshot into the run's snapshot folder and
  passes the matching argv (the fake Claude records its argv, as `host/tests/adapters/claude/fake.rs` does).
- The path check on the Read-deny rows: one test that every row is absolute and contains no `~`.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The snapshot's sandbox settings", "The read-deny list",
  "`permissions.allow: [\"Bash\"]`", "`--permission-mode default`" and the first criterion; 0.3; open questions 24, 25,
  34, 36, 37.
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
  `host/src/file_run.rs`, the fixtures and `packages/claude-contract`.
