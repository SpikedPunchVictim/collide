---
id: ts-0572-oa
kind: task
status: done
title: "One main way to ask an agent"
owners: []
links:
  - { type: blocked-by, to: ts-0498-hb }
---

## Goal

There are four ways to ask an agent: The Desk, "Ask an agent", "New quick prompt" and "Describe what to show". A person
has to know which one does what before they can ask. The Desk becomes the main one.

## Success criteria

- **First, a drawing.** The mockup shows where each of the four goes, and the owner agrees before the app changes.
- One button in the top bar asks an agent, on every page. What the other three can do today can still be done, inside the
  Desk or beside what they change.
- Starting a run from a prompt, and a filter from words, still work when the Desk cannot run. What costs money says so.
- The keys that open them today still do something sensible, and the list of keys is right.

## Tests

- Set with the drawing. At least: each of the four jobs done from its new place, by keyboard.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- `app/src/ask/`, `app/src/loop/PromptBox.tsx`, `app/src/overview/OverviewPage.tsx`. `ts-0498-hb` lets the Desk see and
  arrange the page, which is what "Ask an agent" does today.
- No vendor is assumed: the ask box also takes an ACP agent or an outside MCP client (0.11).

### Progress (2026-12-27)

- Approved by owner (2026-12-27).
- Consolidated the top bar in `app/src/App.tsx` so `The Desk` is the single primary top-bar ask button on every page (with unread failure dot forwarded from board asks).
- Moved `AskButton` inside `DeskDock` (`askSlot`) while preserving `DescribeBox` on `TasksPage` and `PromptBox` on `OverviewPage` as fallbacks when the Desk cannot run.
- Remaining: owner visual check of consolidated layout, keyboard-path browser spec, and full consolidation of quick-prompt/filter actions into the Desk tool surface.

### Completed (2026-12-28, dogfood `run-1798440954964-136`, commit `620cb1e2`)

- Completed 2 `collide/review` rounds + `acc` (`ask_acceptance`: closed with carries per owner decision).
- Merged `DeskButton` top-bar consolidation, `AskButton` inside `DeskDock`, independent `PromptBox`/`DescribeBox` fallbacks, cost wording, and `app/browser/fake-one-ask.spec.ts`.
- Carries: update `docs/mockups/board.html` (`c1`); decide Comms tab top-bar `DeskButton` vs exception (`c2`); verify `PromptBox`/`DescribeBox` with Desk unavailable & run keyboard/Tab browser spec (`c3`).
