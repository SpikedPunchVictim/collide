---
id: ts-0375-zw
kind: task
status: active
title: "Build prompts from templates, artifacts and linked items"
owners: []
links:
  - { type: blocked-by, to: ts-0362-mp }
---

## Goal

Build a phase's prompt from the pack's template or an earlier phase's artifact, with the task's linked items (0.7).

## Success criteria

- A template renders with declared values only; a missing artifact fails the phase and names it.
- Linked items are fenced as text from outside, and never read as instructions of Collide.
- `launch` parameters are typed, have defaults, and reach the prompt. `when:` reads run state, per instance for a
  fan-out.

## Tests

- Snapshot tests; a task whose text tries to close the fence.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 8: Workflow engine (driven by fakes).
- Merged from dogfood run `run-1798557747159-94` (`3d8e0f2d`, 2 review rounds, zero `ask_incomplete_report` retries).
- Verified outside sandbox: `prompt` + `collide_pack` 12/12, `next_phase` lib tests passed,
  `claude_adapter -- next_phase` 13/13 (updated `the_second_phase_starts_from_what_the_first_one_committed` for the
  new `Phase: \`verify\`` heading).
- Kept `active`: `c3` `when:` reads run state only in `when_vars` (hook state storage and `fanout.when` daemon wiring
  not built yet); carries `r2-A-1` (`{{ phase.dir }}` on start phase) and `r1-A-2` (gate hooks get empty `launch`).
