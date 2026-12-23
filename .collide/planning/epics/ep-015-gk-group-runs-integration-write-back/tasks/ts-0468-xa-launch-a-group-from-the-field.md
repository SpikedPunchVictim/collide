---
id: ts-0468-xa
kind: task
status: ready
title: "Launch a group from a selection, a view or a lens"
owners: []
links:
  - { type: blocked-by, to: ts-0467-ym }
  - { type: blocked-by, to: ts-0385-hn }
---

## Goal

Give the Tasks page a group launch with its preview.

## Success criteria

- The preview names each task, those not `ready` and why, and nothing starts until the person confirms.
- A lens group of three made by a fake agent selects exactly those three. No tool of the in-app agent launches: a test
  counts the five names.
- Launching a view starts only its `ready` tasks.

## Tests

- Selection to preview; the tool count; one browser spec.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
