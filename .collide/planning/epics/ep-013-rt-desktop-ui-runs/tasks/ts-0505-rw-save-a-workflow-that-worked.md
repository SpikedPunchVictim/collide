---
id: ts-0505-rw
kind: task
status: active
title: "Save a workflow that worked, and use it again"
owners: []
links:
  - { type: blocked-by, to: ts-0499-dk }
---

## Goal

A workflow made for one request can be kept and used again (owner, 2026-12-23: "I like the reusable workflow idea").

## Success criteria

- After a run, "Save this workflow" asks for a name and keeps it for the person or for the repository. What was special to
  that request (the tasks, the feature's name, the branch) becomes a value to fill in, and the person sees which.
- It is in the launch dialog, `collide run` and the Desk, with what it did last time: cost, time and how it ended.
- "Do that again for <feature>" finds it, fills it in and shows the plan first.
- Grants are not saved: what it does outside the machine is approved at each launch.
- One kept in the repository is trusted as any other workflow of the repository is, and shows in a diff.

## Tests

- Host: save, load, fill in, and a value left out; one from the repository that changed since it was trusted.
- Browser case: save after a run, and launch it on other tasks.

## Notes

- IMPLEMENTATION_PLAN.md: 0.5, 0.7, 0.9 (trust). Saved workflows are ordinary workflow files: no second format.

### Progress (2026-12-27)

- Added `to_saved_template` (strips ephemeral grants) and `fill_template` (requires all declared params) in `host/src/workflow_request.rs` (`workflow_request::tests` passed).
- Wired `workflow.save_template` and `workflow.list_templates` daemon RPCs persisting grant-stripped templates to `workflow_templates.json` (`host/tests/workflow_templates.rs`).
- Remaining: Save/Load dialog, launch-dialog listing with last run outcome, and repository trust-diff check.
- Dogfood `run-1798462262093-138` (`e434ad0c`, `ba22d547`, 7 phases, ~$1.89): fixed `fill_template` single-pass substitution and rejected unfillable param names in `host/src/workflow_request.rs`. Acceptance kept `active`: `c1`, `c2`, `c3`, `c5` remain unmet (no UI/CLI callers or ordinary workflow file storage in repo/personal).
