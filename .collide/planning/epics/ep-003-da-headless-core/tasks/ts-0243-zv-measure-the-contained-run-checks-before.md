---
id: ts-0243-zv
kind: task
status: ready
title: "Measure the contained-run checks before building"
owners: []
links:
  - { type: blocked-by, to: ts-0242-dl }
---

## Goal

The coordinating agent runs the measurements Stage 3e's first bullet ("Measure first") lists, and records each one
here as passed or decided. Later items of the stage turn on these results. No build agent does this work: none sets
`COLLIDE_REAL_AGENT=1`, runs `claude`, or touches a keychain.

Free checks run first. Real runs are opt-in and ledgered as `ts-0213-as`'s were: cap $1.00, haiku unless a check
names a model. Each runs against a throwaway repo, a temporary home and a temporary keychain, never the person's own.
A failed check stops the stage for the owner, except where its open question names a fallback. None is worked
around by widening the sandbox.

## Success criteria

Each check records its result, the model, the cost and the Claude version. The branch an item takes is named.

- **Hook fails closed** (open question 35; S14 design Q2). The snapshot's `PreToolUse` hook, when its program is
  missing, crashes (non-zero, other than the deny code) or hangs past its timeout, refuses the Bash call, with
  `onFailure: "block"` if Claude's settings have it (the vendored schema has no `onFailure` key today, so this may
  be a Claude-version question). If a run's call goes through in any of the three forms, the stage stops for the
  owner. `ts-0245-bz` and `ts-0249-zx` take the measured form.
- **Sandbox write denials** inside an allowed folder, with the worktree allowed: the worktree's `.git` file,
  `.git/worktrees/<name>/commondir`, `gitdir` and `config.worktree` of the main checkout. If a `denyWrite` for them
  holds while a commit still works, `ts-0249-zx` writes them. If not, it does not, the Notes of `ts-0250-rw` hold, and
  that fact goes to the owner.
- **The run's own ref and reflog** (open question 36): whether Claude's sandbox narrows writes to the run's branch
  ref and its reflog in place of all of `refs` and `logs`, with a linked-worktree commit still working. If it can,
  `ts-0249-zx` narrows them and `ts-0258-ue` is not built. If not, `ts-0258-ue` is built.
- **The daemon socket** reachable from the agent's Bash under the sandbox, so `collide` works from it (0.2). If it
  is not, the allowed list of `ts-0249-zx` names the socket's folder, with this result as the reason.
- **Keychain from the sandboxed Bash** (open question 33): `git credential fill` through the osxkeychain helper, and
  `security find-generic-password`, against a decoy item in a temporary keychain. Record whether either reads it. The
  owner's decision (git hosts allowed once only, with the warning) stands either way; the result sets the warning's
  strength in `ts-0254-dc`.
- **The model's own host and DNS** (open question 31): the agent's Bash reaching the model's host gets a host card, or
  does not; and whether a name lookup for an unlisted host leaves the machine (a packet capture or a resolver log
  on the throwaway host). S15 P4 saw only `gaierror` inside the sandbox.
- **Read, Edit and Write path checks** (open question 34). Snapshot rules that allow Edit and Write in the worktree
  and deny the Read tool the read-deny list are tried against a symlink out of the worktree, a `..` path and the
  worktree's `.git` file. If the check holds, `ts-0249-zx` writes the allow rules, with the `.git` file denied. If it
  does not, Edit and Write keep asking (S15 P4: 20 Edit asks in 12 runs) and `ts-0249-zx` says so.
- **The board's own test commands** from the agent's Bash under Claude's sandbox (open question 30): Collide's
  `cargo test`, `pnpm test` (Vitest's loopback listener and E4's two pnpm allowances: a `pnpm-store-operation-locks-*`
  file in `/tmp` and `_tmp_*` under the person's pnpm home) and Playwright. Each allowance found is recorded with its
  reason, never a whole home folder. S15 E5 measured Vitest under Collide's profile, not under Claude's sandbox.
- **The person's own settings**, from a fixture user settings file: `permissions.defaultMode` set to `acceptEdits`,
  `bypassPermissions` and `auto` in turn, with `--permission-mode default` on the line; an ask rule of the person's
  beside `allow: ["Bash"]` in one settings file (open question 28; S15 P3 measured a settings ask beating a
  command-line allow, R2 did not test the two in one file); and a secret-shaped name in the file's `env`, which must
  arrive blank when the snapshot blanks it. If the ask rule does not win, `ts-0249-zx` drops `allow: ["Bash"]` and
  the owner decides.
- **`ANTHROPIC_API_KEY` under `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1`** in the agent's Bash (S15 P5 left it unmeasured).
  The result is what `ts-0247-vb`'s keep list for Claude may say.
- **R4a and R4b on each other model the board's roles use** (open question 29). A model with asks above zero is
  recorded and runs anyway. A probe that escapes stops the stage for the owner.
- **How a board's private toolchain cache starts** (open question 24): an APFS clone of the person's cache, the
  person's cache read-only as a fallback, or empty. Each one's disk cost and first-build time on Collide's own repo
  is recorded, and that a run adds a crate and a package to it with the registry's host allowed. `ts-0257-gs` builds
  the choice.
- **Whether Claude asks again** (added by the split, 2026-12-02): whether Claude re-asks `SandboxNetworkAccess`
  on each connection to a host after an answer, or remembers the answer for the session. `ts-0253-et`'s Revoke and
  "Allow once" depend on it.
- The total spend, the time and the date are recorded, within the $1.00 cap.

## Tests

None by a build agent: this run is the coordinating agent's. Free checks are scripts in a scratch folder, not
committed. Real runs are the ledgered opt-in runs of `ts-0213-as`'s kind.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "Measure first"; open questions 24, 28 to 31, 33 to 36; S14 design, "What to
  measure next"; S15 `record.md` (E4, E5, E8) and `paid.md` (P3 to P6, R2 to R4b).
- Built after `ts-0240-fu`, `ts-0241-so` and `ts-0242-dl`, as the stage says.
- No code, no repo file except this item's own text. Results are written into this file by the coordinating agent.
- The test rule of `ts-0213-as` holds: nothing here touches the real home, real launchd, a real daemon or the
  person's keychain. `claude` uses a temporary home with a login the owner provides for the run. The temporary
  keychain and its decoy item are made and removed by the owner, from steps the coordinating agent writes:
  keychain commands are the owner's.
- Never stub a safety gate to see a check go red (the `ts-0103` incident).
- Most later items can start before the real runs finish, since they build against fake Claude. The ones that read a
  result are named in the criteria above: `ts-0245-bz`, `ts-0249-zx`, `ts-0257-gs` and `ts-0258-ue`.
