---
id: ts-0524-cm
kind: task
status: ready
run: "run-1798035173292-0"
suggest: "keep"
title: "Graph: ease a task that moves to a new place (450 ms) when the walk changes"
owners: []
links:
  - { type: raised-by, to: ts-0495-gm }
---

## Goal

When the goal or the view of the graph changes, its tasks jump to their new places. Let them glide there, so the eye can
follow a task (owner, 2026-12-23: fewer hard transitions).

## Success criteria

- A task that is in the graph before and after a change moves to its new place in 450 ms, and its lines follow it.
- With reduced motion it is at its new place at once.
- The board's largest graph (128 tasks and 321 lines on 2026-12-23) holds 60 frames a second as it moves.

## Tests

- One browser spec: a task's place halfway through, and at once with reduced motion.

## Notes

- Raised by the run of `ts-0495-gm`, which left it out as it was in the notes and not in the criteria.
- `app/src/tasks/Layouts.tsx` places a task by `style`; animate `transform`, not `left` and `top`.
