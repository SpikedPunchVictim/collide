---
id: ts-0523-cl
kind: task
status: ready
title: "Name a combined command by more than its first part"
owners: []
links:
  - { type: raised-by, to: ts-0404-rf }
---

## Goal

The time breakdown shows where the time went when an agent joins several commands in one call.

## Success criteria

- A call such as `sed -i … ; pnpm test` does not count as `sed` alone: its row and tooltip name every executable of
  the line, in order, each kept by the privacy rule of 0.13.
- No time is said to be one command's when the agent timed only the whole call.
- Runs recorded before this keep the one name they have.

## Tests

- `reduce_command` over joined, piped and quoted lines, with no value kept.
- View tests of the row and the tooltip.

## Notes

- Seen in dogfood run 5 (`ts-0405-fy`, 2026-12-23): `sed` held 64% of the time, one call of it 3 m 49 s. The calls were
  edits followed by checks in one line.
- `host/src/tool_calls.rs`, `reduce_command` reads only the first command of a line.
