---
id: ts-0386-cm
kind: task
status: ready
title: "Pick a profile, launch values and the working copy in the preview"
owners: []
links:
  - { type: blocked-by, to: ts-0385-hn }
  - { type: blocked-by, to: ts-0375-zw }
  - { type: blocked-by, to: ts-0376-wj }
---

## Goal

Let the person choose how a run starts.

## Success criteria

- A profile is picked or comes from the view, with its reason and each setting's layer.
- Launch parameters have typed fields with their defaults; a wrong value is refused beside its field.
- Use working copy shows only for a repo pack whose folder differs from the ref, and the run records which was used.

## Tests

- View tests per field type; a daemon test for the working copy.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
