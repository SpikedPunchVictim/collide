---
id: ts-0469-gy
kind: task
status: active
title: "Keep an Up next list in the daemon"
owners: []
links:
  - { type: blocked-by, to: ts-0467-ym }
---

## Goal

Build the ordered list of entries waiting to start (0.11; revision 21).

## Success criteria

- One list a board, kept across a restart. `collide next add|list|move|remove` work for a person and are refused to an
  agent. Each entry says who added it.
- The next entry starts once the one before has landed. A switch lets independent entries overlap up to the cap.
- A run that fails, is stopped or refused pauses the list with a Queue item, until the person resumes, skips or
  removes.

## Tests

- The list's rules with fakes; a restart in each state.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
