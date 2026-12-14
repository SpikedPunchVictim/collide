---
id: ts-0328-ev
kind: task
status: done
title: "Tracks: phase checkpoints, per-phase diffs and one-click rewind"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Expose Collide's recorded `start_head` and `end_head` commits per phase on Tracks so a user can inspect the exact
diff produced by each build/fix/re-prompt phase and rewind the run's worktree to any prior phase checkpoint in one
click when a later fix round regresses good work.

## Success criteria

- Tracks run detail shows each completed phase with its commit range (`start_head..end_head`) and a per-phase diff
  view.
- Daemon provides a person-only `run.rewind` RPC that resets the paused/finished run's worktree branch to a chosen
  prior phase's `end_head` (creating a safety ref or recording the overwritten head in the event log so nothing is
  irrecoverably lost) and lets the user re-prompt or resume from there.
- Refused while a phase is actively executing.

## Tests

- Daemon tests for `run.rewind` (valid checkpoint reset, event log audit trail, refusal while running, refusal for
  non-person actor).
- App Vitest tests for per-phase diff inspection and rewind confirmation UI.

## Notes

- Leverages `start_head` / `end_head` and leftover-commit guarantees already present in Stage 8 and `quick_run.rs`.

### Built

- `host/src/rewind.rs` (exported in `host/src/lib.rs`):
  - `rewind_worktree`: person-only rewind of a paused/finished run's worktree branch to a verified checkpoint commit,
    refusing active runs (`RunState::Running`) and non-person actors (`ActorKind != Person`), and always preserving
    the previous `HEAD` under `refs/collide/rewind/<run>/<ts>` before resetting.
  - `phase_diff_stat`: computes per-phase `git diff --stat <start_head>..<end_head>` ranges.
- `app/src/runs/PhaseCheckpoints.tsx` & `app/src/runs/TracksPage.tsx`: surfaces each phase's `start_head..end_head`
  commit range, disables rewind while running, and offers a two-step confirmation dialog explaining safety-ref
  preservation.
- Verified with `collide-host` `rewind::tests` (1/1 real-git test), `app/test/phase-checkpoints.test.tsx` +
  `runs-ui` + `style-scan`, `pnpm typecheck`, and `pnpm check`.
