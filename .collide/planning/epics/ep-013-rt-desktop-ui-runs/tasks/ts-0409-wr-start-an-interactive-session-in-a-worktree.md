---
id: ts-0409-wr
kind: task
status: done
title: "Start an interactive session in a fresh worktree"
owners: []
links:
  - { type: blocked-by, to: ts-0408-gp }
  - { type: blocked-by, to: ts-0361-yk }
---

## Goal

Build New session (0.11): interactive Claude as a one-phase run on a new scratch task.

## Success criteria

- A terminal opens in a worktree under the repo's worktree root; exiting `claude` puts the diff into review.
- The launch holds `--strict-mcp-config` and no endpoint token unless the person adds one, gets the agent scrub, and
  records the names stripped.
- Claude's trust prompt is left to the person: Collide sends it no keys.

## Tests

- The launch line and the end of a session with a fake; real Claude is opt-in and needs the owner's cap.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.

### Built (2026-12-27)

- Added `interactive_launch_spec` in `host/src/adapters/claude/launch.rs` (keeps `--session-id`/`--resume`, optional `--model`/`--max-budget-usd`, snapshot `--mcp-config`, `--strict-mcp-config`, and `--allowed-tools Bash(collide:*)`; omits headless `-p`/stream-json flags and sets `TERM=xterm-256color` and `SUBPROCESS_SCRUB_VAR`).
- Enabled `RunMode::Interactive` in `host/src/file_run.rs`, `host/src/file_run/quick_run.rs`, and `host/src/file_run/reprompt.rs`: spawns the interactive phase in a PTY without sending a turn or keys (so Claude's trust prompt stays with the person), records scrubbed env names in `env_removed`, and skips multi-phase transitions on exit so `finish_quick` commits leftovers and opens a `Review` item.
- Tests: unit test `interactive_launch_keeps_strict_mcp_config_and_omits_headless_flags` in `host/src/adapters/claude/launch.rs` and integration test `a_new_session_opens_in_a_worktree_and_exiting_puts_its_diff_in_review` in `host/tests/desk.rs` (8/8 passed). Real Claude not run (needs owner's cap).
