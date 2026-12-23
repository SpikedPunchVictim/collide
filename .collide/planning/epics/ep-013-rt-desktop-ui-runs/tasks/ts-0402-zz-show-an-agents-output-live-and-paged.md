---
id: ts-0402-zz
kind: task
status: ready
title: "Show an agent's output live, and page back through it"
owners: []
links: []
---

## Goal

Give Tracks an output pane for a selected track, phase or task with a run (0.11). `run.output` is served.

## Success criteria

- New output appears as it comes, and older output loads in pages. A 10 MB result neither freezes the page nor loads
  whole.
- HTML, ANSI codes and links in the output are shown as text and run nothing.
- It works the same on a finished run.

## Tests

- Reducer tests for paging and live joins; a browser spec on hostile output.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
