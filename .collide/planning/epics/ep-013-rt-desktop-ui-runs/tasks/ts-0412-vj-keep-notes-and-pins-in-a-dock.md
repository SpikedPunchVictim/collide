---
id: ts-0412-vj
kind: task
status: review
title: "Keep notes and pins beside a session, in a dock on every page"
owners: []
links:
  - { type: blocked-by, to: ts-0411-kt }
---

## Goal

Add the person's notes, pins and the dock (0.11).

## Success criteria

- A pin survives `/compact`; ending the session offers to delete its pins, ticked.
- Notes typed before an app restart are still there, and none is in the repo.
- The dock opens on every page on the newest live session.

## Tests

- Store tests for notes and pins; a browser spec across two pages and a reload.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
