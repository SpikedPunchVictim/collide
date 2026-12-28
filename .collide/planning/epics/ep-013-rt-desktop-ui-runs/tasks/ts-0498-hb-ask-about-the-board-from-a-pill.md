---
id: ts-0498-hb
kind: task
status: done
title: "Open the Desk from anywhere, knowing what is on screen"
owners: []
links:
  - { type: blocked-by, to: ts-0459-nj }
  - { type: blocked-by, to: ts-0494-tf }
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

The Desk is the agent behind every place a person can talk to Collide (owner, 2026-12-23). On the Tasks page it is a
pill: "Can we focus on this feature" leaves only that feature's tasks on the board, and the next words are about those
tasks.

## Success criteria

- The Desk opens from a pill on the Tasks page, beside "Filters" and "Epics", and from Tracks, the Queue, a task's
  drawer and the plan. It is the same session and conversation everywhere.
- With each message it can read what is on screen: the page, the view and its tasks, the task or run that is open. The
  person sees what is shared, and can leave it out.
- "Focus on <feature>" shows only that feature's tasks, as chips a person can edit or undo. When no epic or label says
  which tasks belong, the agent picks them, says why for each, and the person can add or take out one.
- "Whole board" ends the focus. What the agent changed on screen is marked, with Undo.
- A simple request is done at once, with no plan card.

## Tests

- Host: what is shared from each page, and nothing more; a private item is left out where the plan says so.
- Browser cases with a fake agent: open it in two places, focus, a follow-up on it, a task taken out, undo.

## Notes

- IMPLEMENTATION_PLAN.md: 0.11 (the Desk; the ask box), Stage 9e. The board tools are Stage 6b's (`app/src/ask/`).
- Discuss (`ts-0462-ap`) puts a line in the Desk's input from a run or a follow-up; use the same way in.
- Drawn in `docs/mockups/board.html`, the Tasks page (note 111): pills in the board's own row at the left, one panel
  open at a time. Asked for by the owner on 2026-12-23, who has yet to agree to the drawing.
- Its chat is the shared one, `ts-0545-ch`. Do not build another.

### Progress (2026-12-27)

- Added `app/src/desk/context.ts` (`buildScreenContext`, `describeSharedContext`) with privacy exclusion and user opt-out (`app/test/desk-context.test.ts` passed).
- Added `app/src/desk/DeskPill.tsx` (`Ask the Desk` + `Share view` toggle) mounted beside `Filters`/`Epics` on `TasksPage`, wired to `setDockOpen(true)` in `App.tsx` (`app/test/desk-pill.test.tsx`).
- Added `app/src/desk/focus.ts` (`applyFocus`, `removeFocusTask`, `addFocusTask`, `clearFocus`, `undoFocus` + `app/test/desk-focus.test.ts`) and surfaced the live shared-context summary toggle inside `DeskDock.tsx`.
- Added `app/src/desk/FocusChips.tsx` and mounted it on `TasksPage` wired to `App.tsx` focus state (`app/test/focus-chips.test.tsx`).
- Remaining: trigger focus state from Desk tool messages, send context payloads over daemon protocol, and add browser spec.

### Completed (2026-12-27, dogfood `run-1798429855040-134`, commit `89a35cf9`)

- Completed 3 `collide/review` rounds + `acc` (`ask_acceptance`: closed with carries per owner decision).
- Merged after verifying `app typecheck`, `desk-*` + `focus-chips` (10/10).
- Carries: wire `openRunId` into `buildScreenContext` in `App.tsx` (so `open_run` is populated); mark agent-made focus & multi-step Undo; pass `privateTaskKeys`; run `app/browser/fake-desk.spec.ts` and live Desk agent check.
