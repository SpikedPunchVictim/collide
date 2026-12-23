---
id: ts-0506-ev
kind: task
status: ready
title: "Keep an Events page the Desk posts to"
owners: []
links:
  - { type: blocked-by, to: ts-0461-sr }
---

## Goal

One page lists the major things that happened on the board, newest first, such as a PR that was opened (owner,
2026-12-23). The Desk decides what is worth an event and writes it. The page knows nothing of workflows or of kinds of
event.

## Success criteria

- An event has a title, a time, and optionally a text, links, and a list of named values, such as `branch` or `checks`.
  It can point at tasks and runs, which open from it. No kind of event has code of its own.
- `collide event post` adds one, with `--json`; `collide event list` reads them. Collide sets the time and who posted
  it, and neither can be given by the caller.
- The Desk's instructions tell it to post what a person would want to find later, and not each step.
- A step of a workflow the Desk wrote can post while the Desk is idle. Its event names the run, and the page says so.
  Any other run's agent is refused.
- An event is what an agent said. When Collide itself did the thing (`ts-0504-sg`), the event links to that record and is
  marked as confirmed; otherwise it is not.
- An event cannot be edited. A later one can add to it, such as "merged", and shows under it.
- The page updates live, survives a restart, can be searched, and shows what is new since the last look. An empty page
  says what will appear there, and one that cannot be read says so.
- Text is shown as text. A link opens only on a click, only for `http` and `https`, and its address can be seen first.

## Tests

- Host: post and list; the time and poster set by Collide; a refused caller; size limits; a restart.
- Browser cases on the fake backend: a PR event with a link and values, a later event under it, new since the last look,
  empty and failed lists, a `javascript:` link that does nothing.

## Notes

- IMPLEMENTATION_PLAN.md: 0.11, Stage 9e: The Desk. A new page in `app/src/frame/tabs.ts`, with its command and key.
- The Queue holds what needs the person; this page holds what happened, and asks for nothing.
