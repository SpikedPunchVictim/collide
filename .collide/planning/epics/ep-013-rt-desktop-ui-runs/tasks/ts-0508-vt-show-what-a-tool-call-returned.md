---
id: ts-0508-vt
kind: task
status: ready
title: "Show what a tool call returned"
owners: []
links:
  - { type: blocked-by, to: ts-0403-bm }
---

## Goal

Opening a tool call shows the text it returned, as a terminal would. The output pane shows the call and only the size of
its result (`ts-0402-zz`).

## Success criteria

- The text is read from the run's journal when a call is opened, a page at a time. It is not put in an event, a notice or
  the store: `ToolResultSize` keeps the size alone (0.13).
- It works on a live run once the call has ended, and on a finished run. A result that was cut or saved to a file by the
  agent's tool says so.
- It is shown as text: HTML, ANSI codes and links in it run nothing. A 10 MB result neither freezes the page nor loads
  whole.
- A result that is not text, such as a picture, is named with its kind and size.

## Tests

- Host: a page of a result, a refused call, a missing one, one over the page size, one that holds an ANSI escape.
- One browser case: open a call, page through its result.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar. `host/src/run_output.rs` pages the
  journal today.
