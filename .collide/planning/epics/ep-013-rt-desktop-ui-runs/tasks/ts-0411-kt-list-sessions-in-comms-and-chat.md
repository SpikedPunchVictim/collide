---
id: ts-0411-kt
kind: task
status: ready
title: "List sessions in Comms, and chat with one"
owners: []
links:
  - { type: blocked-by, to: ts-0407-vs }
  - { type: blocked-by, to: ts-0409-wr }
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

Build the Comms tab: its list by day, Chat, Inputs and results, and Terminal (0.11; notes 19 to 33).

## Success criteria

- A New session shows as Chat, drawn from its transcript, with its terminal one click away.
- A message typed in Chat is answered in the same session, and the terminal shows both.
- A live session, a finished one and one not seen are told apart by more than colour.

## Tests

- Transcript to chat over fixtures; a browser spec that types in Chat with a fake.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
- Moved up with `ts-0433-fz`, which waits for it (owner, 2026-12-23).
- Its chat is the shared one, `ts-0545-ch`. Do not build another.
