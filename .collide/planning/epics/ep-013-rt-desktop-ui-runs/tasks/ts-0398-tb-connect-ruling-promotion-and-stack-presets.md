---
id: ts-0398-tb
kind: task
status: active
title: "Connect ruling promotion and the stack presets banner"
owners: []
links: []
---

## Goal

Make two finished parts reachable. `PromoteRulingDialog` with `host/src/promote_ruling.rs` (`ts-0331-jy`), and
`StackPresetsBanner` with `host/src/stack_presets.rs`, have no caller (read in the code, 2026-12-23).

## Success criteria

- Dismissing a finding or answering a question offers Add to instructions; the dialog shows the text and the file, and
  only a person's confirm writes it.
- The first-run page shows the presets found in the repo, with the source of each.
- Both go through new, versioned protocol methods.

## Tests

- Daemon tests for both methods, with an agent's call refused; browser specs on the fake owner.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9a: Launch, Queue and accept.
- Merged from dogfood run `run-1798559632697-96` (`0f813dfc`, 3 review rounds, zero `ask_incomplete_report` retries).
- Verified outside sandbox: `@collide/app` typecheck ok, `stack-presets` + `owner-methods` + `drawer` 229/229,
  `promote_ruling` + `app_actions` lib tests passed, `daemon_corpus -- the_stack_presets` 2/2.
- Kept `active`: `c1` Dismiss/Proceed on review-loop `AskHumanItem` cards (`ask_reversal`, `ask_budget`) does not yet
  offer "Add to instructions"; browser specs not run in this batch.
