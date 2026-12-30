---
id: ts-0378-hc
kind: task
status: done
title: "Start an agent where its workflow says"
owners: []
links:
  - { type: blocked-by, to: ts-0372-qr }
---

## Goal

Build `start: root | workspace | <folder>` (0.4; revision 22).

## Success criteria

- `agentWorktrees: true` starts at the line root by default, any other workflow in its workspace, and a folder start
  in that folder. The preview names each and warns for the person's checkout.
- `start: root` is refused for a `readOnly` role, an experiment arm and an untrusted author's task, also from a
  per-board override.
- A task write at a root with a live phase is committed by `record` in the same step; a second root-started phase on
  the line waits; an agent's edit of a root file is flagged.

## Tests

- One test per start, refusal and flag.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- Dogfooded via `collide/review-agy` (`run-1798621003770-635`, `8fe8361e`); c1–c3 all met at the Stage 8 boundary. Verified: `start_location`+`workflow_engine`+`settings_layers` 92/92, `write_guard` 42/42, `file_run::quick_run` 2/2, `preview_and_start_match_on_root_start_acceptance_and_refusals` 1/1, `names: ok`. Carries: `r2-H-1`, `r1-A-4`, `r1-H-2`, and host launch wiring (`resolve_start_dir`, `at_root: true`, `try_start_at_root`, `flag_root_file_edit`).
