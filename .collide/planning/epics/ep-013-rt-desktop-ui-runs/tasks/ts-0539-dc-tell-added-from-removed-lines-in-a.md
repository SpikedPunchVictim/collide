---
id: ts-0539-dc
kind: task
status: done
title: "Tell added from removed lines in a diff at a glance"
owners: []
links: []
---

## Goal

Added and removed lines are a 10% tint of green and red, which are hard to tell apart (owner, 2026-12-23).

## Success criteria

- An added and a removed line differ at a glance, in light and in dark, and not by colour alone.
- The text of both keeps a contrast of 4.5:1 or more.

## Tests

- The kinds' colours and marks in `app/test/diff-lines.test.tsx`; the diff's browser specs.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b.

### Built

- `app/src/drawer/DiffLines.tsx`: the row's fill is 20%, the line number and its bold mark sit on 35% with a solid edge.
  Worked out from the tokens, the text has 9.4:1 or more on a row and 6.5:1 or more in the gutter.
