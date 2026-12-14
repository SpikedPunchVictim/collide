---
id: ts-0326-ak
kind: task
status: ready
title: "Review UI: inline diff comments compiled into structured re-prompt"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Let the user click lines or hunks inside the Queue review diff viewer to leave PR-style inline comments and submit
them together as a single structured `re-prompt`, replacing manual file/line descriptions in a plain text box.

## Success criteria

- Diff viewer supports attaching, editing, and deleting inline comments anchored to file path + line/hunk range.
- Pending comments appear as a compact list beside the Review actions (Accept / Re-prompt / Discard), and submitting
  `Re-prompt` formats all anchored comments plus any general note into one clear, structured re-prompt payload sent
  to the resumed run.
- Comments are preserved if the user switches tabs before submitting and cleared once submitted or discarded.

## Tests

- Vitest unit tests for comment anchoring, edit/delete state, and structured re-prompt formatting.
- App UI test (Vitest + fake-owner Playwright spec) adding two inline comments across two files and verifying the
  exact `run.reprompt` / `queue.answer` payload.

## Notes

- Fits directly into the Queue diff review surface built in `ts-0319-wy`.
