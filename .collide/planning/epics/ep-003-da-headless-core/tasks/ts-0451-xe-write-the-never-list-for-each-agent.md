---
id: ts-0451-xe
kind: task
status: ready
title: "Write the never-list into each other agent's own config"
owners: []
links:
  - { type: blocked-by, to: ts-0349-dz }
---

## Goal

Render the never-list in the form each agent reads (S14 design; open question 26). No other agent may write before
this is measured for it.

## Success criteria

- Renderers exist for a pre-tool hook, opencode's permissions, Gemini's policy file, goose's approve mode and pi's
  gate extension.
- Each is marked unmeasured until its plain forms are refused by the real agent, and an adapter for an unmeasured
  agent is refused a mutating role.
- Codex's adapter never answers with `acceptForSession`.

## Tests

- A snapshot per renderer; the refusal of an unmeasured agent; an opt-in check per real CLI.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3g: The policy engine for other agents.
- Neither Codex nor Gemini is installed on the owner's machine. The forms come from documentation: check it again
  first.
