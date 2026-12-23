---
id: ts-0348-ey
kind: task
status: ready
title: "Complete the escape suite of the whole-process profile"
owners: []
links:
  - { type: blocked-by, to: ts-0344-cc }
---

## Goal

Cover every denial Stage 3f's criteria name. `host/tests/containment_3f.rs` holds 13 probes; the rest are missing or
not named.

## Success criteria

- Under the real profile a python child gets `PermissionError` or `EPERM` for each row of the plan's list: planted
  secrets in a temporary home and a sibling `.env`; a fake Docker socket and ssh-agent socket; a decoy keychain item
  through `git credential fill`; `open`, `osascript`, a `launchctl` job and a preference write; the main checkout's
  `.git/config` and hooks; the worktree's git pointers; the owner's CLI token file.
- Every test demands the specific error, not only a failure.
- `git commit`, `cargo build` and `pnpm run` work in the same worktree.
- A gate test planted by a fake agent reads a planted secret and cannot send it to an unlisted host. The check is on
  the listening end.

## Tests

- These are the tests. They are opt-in per OS and use a temporary home and keychain only.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- Never point a probe at the person's real keychain or home.
