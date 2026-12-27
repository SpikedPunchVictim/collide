---
id: ts-0506-ev
kind: task
status: done
title: "Keep an Events page the Desk posts to"
owners: []
links:
  - { type: blocked-by, to: ts-0461-sr }
---

## Goal

One page lists the major things that happened on the board, newest first, such as a PR that was opened (owner,
2026-12-23). Events are completely agnostic: the Desk decides what is worth one and supplies everything it shows. The page
knows nothing of workflows or of kinds of event.

## Success criteria

- An event is a title and a body the Desk writes in Markdown: text, headings, lists, tables, code, links and attached
  pictures, in the order it wants. It may add a label and an icon of its own choosing. There is no list of kinds and no
  field for one: a kind nobody thought of needs no change to Collide, and only the title is required.
- The list shows the title, label and time, and the event opens to its whole body. An id of a task or a run in the body
  opens it.
- `collide event post` adds one, with `--json`; `collide event list` reads them. Collide sets the time and who posted
  it, and neither can be given by the caller.
- The Desk's instructions tell it to post what a person would want to find later, and not each step.
- A step of a workflow the Desk wrote can post while the Desk is idle (owner agreed, 2026-12-23). Its event names the run, and the page says so.
  Any other run's agent is refused.
- An event is what an agent said. When Collide itself did the thing (`ts-0504-sg`), the event links to that record and is
  marked as confirmed; otherwise it is not.
- An event cannot be edited. A later one can add to it, such as "merged", and shows under it.
- The page updates live, survives a restart, can be searched, and shows what is new since the last look. An empty page
  says what will appear there, and one that cannot be read says so.
- The body is drawn by the app's safe Markdown: no HTML or script runs, and nothing is loaded from the network. A link
  opens only on a click, only for `http` and `https`, and its address can be seen first.

## Tests

- Host: post and list; the time and poster set by Collide; a refused caller; size limits; a restart.
- Browser cases on the fake backend: a PR event with a link and a table, an event of a made-up
  kind with a picture, a later event under it, new since the last look,
  empty and failed lists, a `javascript:` link that does nothing.

## Notes

- IMPLEMENTATION_PLAN.md: 0.11, Stage 9e: The Desk. A new page in `app/src/frame/tabs.ts`, with its command and key.
- The Queue holds what needs the person; this page holds what happened, and asks for nothing.

### Built (2026-12-27)

- Added `host/src/events_feed.rs`, `host/src/events_cli.rs` (`collide event post/list`), `BoardEventWire` / `EventPostParams` / `EventListParams` / `EventListResult` / `Notice::EventPosted` in `core/src/owner/board.rs`, `core/src/owner.rs`, `core/src/schema.rs`, `host/src/event_hub.rs`, and `host/src/daemon.rs` (persisting to `events.jsonl` in the data dir, setting id/timestamp/poster in Collide, and refusing unauthorized run agents).
- Updated Desk brief in `host/src/adapters/claude/desk.rs` to post major outcomes via `collide event post`, not every step.
- Added `Events` tab (key `6`) in `app/src/frame/tabs.ts`, `app/src/frame/actions.ts`, `app/src/frame/Frame.tsx`, and live `<EventsFeed>` in `app/src/events/EventsPage.tsx` mounted in `app/src/App.tsx`.
- Tests: `events_feed::tests`, `host/tests/events_feed.rs`, `app/test/events-page.test.tsx`, `app/test/frame.test.tsx`, and `pnpm -r typecheck` all passed.
