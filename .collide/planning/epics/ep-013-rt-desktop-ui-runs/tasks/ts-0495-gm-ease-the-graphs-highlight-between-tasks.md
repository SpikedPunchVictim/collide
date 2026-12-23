---
id: ts-0495-gm
kind: task
status: done
title: "Ease the graph's highlight from one task to the next"
owners: []
links: []
---

## Goal

Pointing along the Tasks page's graph moves the light smoothly from one chain of tasks to the next (owner, 2026-12-23).
Today the light is cleared as the pointer leaves a task, so the whole graph jumps to full brightness between two tasks,
and every change is at once. The model is a graph in another dashboard of the owner's.

## Success criteria

- Going from one task to another never shows the whole graph at full brightness in between. The light is cleared only
  after the pointer has been off every task for about 200 ms, or has left the graph, and it then fades.
- A task's whole chain is lit: all it waits on, and all that waits on it, with the lines between. The task itself and
  its direct neighbours stand out the most, and each step further is a little fainter.
- Tasks and lines fade between lit, dimmed and plain in about 200 ms. The lines of the lit chain have a soft glow that
  slowly swells and eases.
- Keyboard focus does the same as the pointer.
- With reduced motion the light changes at once and nothing glows in and out.
- The graph of this repo's board (over 500 tasks) stays smooth: no long frame on a move, measured.

## Tests

- Model: the chain of a task and each member's distance, with a cycle and with a task that has no links.
- Browser cases: from one task over a gap to the next, sampled through the move, never all at full brightness; leaving
  the graph clears it; focus; reduced motion.

## Notes

- `app/src/tasks/Layouts.tsx` (`Graph`, `NODE`, `LINE`) and `lightOf`. Use the motion tokens in `app/src/index.css`.
- That graph's values: dimmed tasks at 0.4 and lines at 0.35; opacity over 200 ms; a moved node over 450 ms with
  cubic-bezier(0.2, 0.8, 0.2, 1); the glow is a 4 s ease-in-out that alternates.
