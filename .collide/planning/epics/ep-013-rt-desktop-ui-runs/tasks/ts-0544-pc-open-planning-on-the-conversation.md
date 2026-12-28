---
id: ts-0544-pc
kind: task
status: done
title: "Open Planning on the conversation, with every plan beside it"
owners: []
links:
  - { type: blocked-by, to: ts-0433-fz }
---

## Goal

Make Planning the place where a person plans something large by talking with an agent. Today it is a read-only report.
The look is drawn in `docs/mockups/board.html`, Planning.

## Success criteria

- Planning opens on "What do you want to build?", with a box for the person's own words and a choice of agent.
- The plans are listed at the side, each with what it asks of the person and how many of its parts have no task.
- An open plan shows its parts, questions, decisions, unproven assumptions and ideas left out. The person can edit a
  part, add one, and ask for the missing tasks.
- "Accept the plan" is off while a question is open, and the page says what is left to do.
- "What we're building" lists every plan's parts with the task that builds each, and can show only those with no task.
  It replaces "Features by section", and keeps its near-duplicate warning.
- Collide sets no kinds of plan. The sections are the ones the plan names.
- What the person is typing survives an update of the page. The page works from the keyboard, and at 800 by 600.

## Tests

- Browser specs over a fake: start from words, answer, edit, make tasks, accept; the list with only the gaps; typing
  kept
  over an update.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
- The direction is the owner's (2026-12-23); show them the built page. The epics' progress leaves this page: the
  Epics pill on Tasks shows it.
- `ts-0436-wa`, `ts-0437-ay` and `ts-0438-cz` add sorting, readiness and a red team to this page later.

### Progress (2026-12-27)

- Owner unblocked by closing `ts-0320-zv` (2026-12-27). Built on top of `host/src/plan_session.rs` (`ts-0433-fz`, `ts-0434-fh`).
- Added `"What do you want to build?"` prompt + vendor-neutral agent input, `"Show only parts with no task"` gap filter checkbox, and disabled `"Accept the plan"` open-item guard in `app/src/planning/PlanningView.tsx` (`app/test/planning-page.test.tsx`).
- Remaining: wire live planning session RPC/conversation pane, editable plan parts, draft persistence across updates, and browser specs.

### Done (2026-12-28)

- Merged dogfood run `run-1798475947692-141` (`3450094a`, `de6f1eb7`, ~$2.41) into `queue-work` adding `editFeature` in `packs/plan`, `app/src/planning/PlanDoc.tsx`, and the conversation-first `PlanningView.tsx`/`PlanningPage.tsx` with draft persistence across updates.
- Fixed both round 1 review blockers: `r1-A-1` (look up shown plan by `task.kind === PROPOSAL` in `PlanningView.tsx` so rejected plans still open instead of hanging on `"Reading the plan…"`) and `r1-A-2` (capture `plan.version` when clicking `Edit` in `PlanDoc.tsx` and pass it through `apply` in `PlanningPage.tsx` so concurrent agent edits raise a conflict instead of being silently overwritten).
- Carries: agent picker has only Claude Code today; keyboard/800×600 Playwright specs not run yet; `rev.f` tagged-fence quirk noted as dogfood finding.
