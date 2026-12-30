---
id: ts-0376-wj
kind: task
status: review
title: "Resolve a run's profile"
owners: []
links:
  - { type: blocked-by, to: ts-0372-qr }
---

## Goal

Let a profile set the packs in use, the default workflow, launch values, model aliases and context options (0.7).

## Success criteria

- `--profile` on the CLI and the view's `profile:` pick one; the preview says which and why, and names each setting's
  layer.
- Under a profile that switches a fixture gate pack off and sets `compact_at`, the gate does not fire and the launch
  carries the option.
- An unknown profile is refused with the known names.

## Tests

- Layer order, and the fixture above.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
