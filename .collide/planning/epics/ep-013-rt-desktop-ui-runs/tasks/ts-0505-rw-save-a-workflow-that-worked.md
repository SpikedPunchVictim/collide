---
id: ts-0505-rw
kind: task
status: review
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

### Done (2026-12-28)

- Added ordinary YAML workflow file persistence (`slugify_template_name`, `to_workflow_yaml`, `template_file_hash`, `check_template_trust` in `host/src/workflow_request.rs`), writing grant-free `.yaml` files under `<runs_dir>/../workflows/<slug>.yaml` (`scope: "personal"`) or `<board_root>/.collide/workflows/<slug>.yaml` (`scope: "repo"`) in `workflow_save_template` (`host/src/daemon.rs`, `core/src/owner/run.rs`, `host/tests/workflow_templates.rs`).
- Added `app/src/desk/SavedWorkflows.tsx` (mounted in `app/src/runs/LaunchDialog.tsx` with `last_outcome`, required param inputs, and grant-free notice) and the `"Save this workflow"` inline panel in `app/src/desk/WorkflowProposalCard.tsx` (`app/test/saved-workflows.test.tsx`).
- Carries: `collide run` `--template` CLI option, live Desk `"Do that again for <feature>"` wiring, and Playwright save/relaunch spec still open.
- Ready for follow-up `collide/review` dogfood pass covering YAML file storage, trust-hash check, `SavedWorkflows`, `LaunchDialog`, `WorkflowProposalCard`, and `AskHumanItem` (`app/src/loop/Queue.tsx`).
- Dogfood pass 2 (`run-1798484416165-861`, `d305d082` + `426acce9`, 7 phases, ~$2.16): fixed YAML comment injection on CR/LF, refused slug collisions across saved workflow files, and made `SavedWorkflows` in `LaunchDialog` honestly read-only until saved-workflow launch is built. Kept `active`: acceptance still lists `c1`, `c2`, `c3`, `c5` unmet (wire `WorkflowProposalCard` into Desk, `collide run --template`, runnable saved YAML format, and `check_template_trust` on load).
- **Owner decision (2026-12-28, answering `qu-0007-gh` = B, `qu-0010-xq` = pack):** Save each reusable workflow as an ordinary local **pack** (`pack.yaml` + prompt file per step) with an explicit `params` key on the workflow entry (personal `dev:` pack or repo pack under `.collide/`), loaded and trusted by the existing pack loader (`no second format`). Wire save/replace confirmation, launch from dialog + `collide run` + Desk, `last_outcome` from the run record, and trust re-check when a repo file changes.
- Dogfood pass 3 (`run-1798503691187-263`, `4b84bbab`, `12dc6d66`, `0e96a63a`, 10 phases, ~$4.32): converted saved workflows to real local packs (`pack.yaml` + prompt files) with `params:` on `Workflow`, enforced repo path containment, refused Collide setting names, and added explicit overwrite confirmation (`workflow_request` 14/14, `workflow_templates` 2/2, `names: ok`). Kept `active`: remaining carries are auto-registering saved packs in `board.yaml`/personal link, mounting `WorkflowProposalCard` after a run, `collide run --template`, Desk `"Do that again"`, and browser save/relaunch spec.
- Pack format (2026-12-28): `workflow.save_template` writes a pack (`pack.yaml` + `prompts/<step>.md`, `params` on the workflow entry) to `<data dir>/packs/<slug>/` or `<repo>/.collide/packs/<slug>/`; `replace: true` to overwrite. Loading, launching, `collide run`, Desk, `last_outcome` and the browser case are not built.
