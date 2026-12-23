---
id: ts-0319-wy
kind: task
status: done
title: "Stage 9a/9b minimal slice: launch, Tracks list, Queue review and accept from the board"
owners: []
links:
  - { type: blocked-by, to: ts-0318-dx }
---
## Goal

Wire the desktop app's Tasks, Tracks, and Queue tabs directly to the Stage 8 workflow engine so a user can pick any
ready task on the board, preview and launch a workflow (`collide/quick` or `collide/review`), watch live phases and
output in Tracks, answer Queue prompts/decisions, and review + accept/re-prompt/discard the finished run.

## Success criteria

- Tasks task drawer and selection offer Launch → Run Preview (workflow, roles/models, start folder, warnings,
  `accepts` check) backed by the engine's `run.preview` / `run.start`, replacing the scratch-only thin-loop detour.
- Tracks shows active and recent runs in a List view with live phase progress, round badge, streaming log/output
  tail, and stop/take-over controls.
- Queue surfaces live permission/host asks, `ask_human` decisions (with options/recommended), `unverified` gate
  holds, and final Review items with diff view, Accept (integrate + `record`), Re-prompt, and Discard.
- End-to-end Playwright test against the real daemon + fake Claude launches a `.collide/planning/` task from Tasks,
  watches it progress through `collide/review` on Tracks, resolves a Queue item, and accepts it cleanly.

## Tests

- Vitest unit tests for launch preview, Tracks list reducer/view, and Queue answer/review actions.
- Playwright browser test (`app/browser/`) driving the full Tasks → Launch → Tracks → Queue → Accept flow over the
  bridge against a fake Claude adapter.

## Notes

- Intentionally minimal: defers Tracks Timeline layout, menu bar widget, metrics/compare (9c), planning UI (9d), and
  Desk (9e) until after dogfooding (`ts-0320-zv`).

### Built

- Daemon (`host/src/daemon.rs`, `host/src/file_run.rs`, `host/src/file_run/quick_run.rs`): wired `Method::RunPreview`
  (`run.preview` resolving workflow phases, implementations, branch, guard mode, and task readiness), extended
  `run.start` to support both `collide/quick` and `collide/review` workflows and non-scratch board tasks (`plan:`,
  `github:`, etc.) via `BoardTaskOps` (`Weak<Shared>` bridge), with status moves across `active -> review -> done`
  and `record_touched` on `done`.
- App (`app/src/loop/state.ts`, `app/src/loop/loop.ts`, `app/src/runs/{LaunchDialog,TracksPage,QueuePage}.tsx`,
  `app/src/drawer/{Drawer,DrawerView}.tsx`, `app/src/tasks/TasksPage.tsx`, `app/src/frame/Frame.tsx`,
  `app/src/App.tsx`): added `Launch…` button on ready tasks in the Task Drawer opening `LaunchDialog` backed by
  `run.preview` + `run.start`, live `TracksPage` run list with phase/round badges, stop-run control and quick-prompt
  drawer, live `QueuePage` with Queue count badge in `Frame` and full Accept / Re-prompt / Discard review flow.
- Verified with `claude_adapter` `quick_run` integration tests (26/26), `app/test/runs-ui.test.tsx` + `frame` +
  `drawer` + `loop-page` + `loop-view` + `style-scan` (463/463), `pnpm typecheck`, and `pnpm check`.
