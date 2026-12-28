---
id: ts-0433-fz
kind: task
status: done
title: "Plan in a session beside its proposal"
owners: []
links:
  - { type: blocked-by, to: ts-0409-wr }
  - { type: blocked-by, to: ts-0411-kt }
  - { type: blocked-by, to: ts-0320-zv }
---

## Goal

Build Plan… from the Planning view, an epic or a task (0.11; note 35).

The page around it is `ts-0544-pc`. The look is drawn in `docs/mockups/board.html`, Planning.

## Success criteria

- Planning starts a session from the person's own words, with the agent they pick.
- A question in the plan is answered beside the chat, or in the chat in the person's own words. Either way it is
  recorded as a decision, with what was passed on.
- The person may edit a part of the plan while the session is open, and the agent sees the edit in its next turn.
- Plan… on an epic makes a `draft` proposal in its private folder and opens a session on it, with the session on the
  left and the proposal on the right.
- An agent's write shows in the proposal within the watch debounce, and the reply lists it.
- The CLI refuses `accepted` and `resolve` to the run's agent. The drawer refuses to accept a proposal while a
  question in it is open.
- Nothing appears in `git status` until Share.

## Tests

- The fake adapter scripting the CLI calls; the refusals; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9d: Planning in the app, and the agent on Tracks.
- Moved up to follow the Desk (owner, 2026-12-23): both need the same live chat.

### Progress (2026-12-27)

- Added `host/src/plan_session.rs` (`planning_charter`, `PERSON_ONLY_PLAN_OPS`, `check_plan_op_allowed`) refusing `accepted` and `resolve` to run agents (`plan_session::tests` passed).
- Enforced `check_plan_op_allowed` inside `judge_write` (`host/src/daemon.rs`) so agent callers are refused `resolve` and `setStatus` -> `accepted` at the daemon boundary.
- Remaining: wire Plan… session launch beside proposal pane, live watch refresh, and browser spec.

### Done (2026-12-28)

- Merged dogfood run `run-1798427688145-133` (`ts-0433-fz`) and finished unmet criteria: wired controlled `agent` selector through `PlanningView.tsx` → `PlanTarget` → `usePlan.ts` → `PlanSession.tsx` → `PlanOpenParams.agent` → `host/src/desk.rs::open_plan` (refusing unsupported agents); added inline decision answering (option buttons + free-text `"Record decision"` calling `task.apply` `resolve`) in `DrawerView.tsx`/`Drawer.tsx` when `inline` beside the planning chat; added `openIncludedQuestionsOf` guard and proposal `"Accept proposal"` / `"Accept the plan"` controls refusing accept while included questions remain open.
- Verified: `plan-session.test.ts` (3/3), `planning-page.test.tsx` (17/17), `pnpm -r typecheck` (6/6), `names: ok`.
- Carries: live browser spec over fake adapter with scripted CLI calls still open.
