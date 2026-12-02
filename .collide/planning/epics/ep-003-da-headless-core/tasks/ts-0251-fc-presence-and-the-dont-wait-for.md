---
id: ts-0251-fc
kind: task
status: ready
title: "Presence and the don't-wait-for-me launch option"
owners: []
links:
  - { type: blocked-by, to: ts-0250-rw }
---

## Goal

A run's presence, set at launch, and what it does to a request that would ask (0.3, "When no person is present"; open
question 12). Presence is absent for a run launched with "don't wait for me", an option this item adds to the Loop
page's launch, and for an Autopilot run (Stage 11, which sets it when it exists). It is present otherwise. With
presence absent, a request that would ask the person is refused with a message the agent sees, the refusal is
recorded on the run, and the run goes on. A closed app or a slow answer does not make a person absent (S15 E2: a 30 s
time-out would have refused 10 of 81 asks, all of which the person allowed).

This item covers the requests the daemon already queues: Claude's `can_use_tool` asks (`ask_permission` in
`host/src/phases.rs`). `ts-0253-et` applies the same rule to a host request.

## Success criteria

- `RunStartParams` (`core/src/owner/run.rs`) takes presence (a type of its own, `present` or `absent`, not a
  boolean on the wire: `Presence`, field `presence`). It is recorded on the run's record, and the launch-facts method of
  `ts-0246-ft` returns it. The
  default is `present`, and an old payload without it is `present`.
- The Loop page's launch panel (`app/src/loop/PromptBox.tsx`) has a "Don't wait for me" choice, off by default, with
  one line saying what it does in plain words: "Asks are refused and the run goes on." A send-back (re-prompt)
  carries the choice as it carries the budget (`ts-0235-bk`).
- In `host/src/phases.rs`, with presence absent, `ask_permission` does not make a Queue item. It answers `Deny` with a
  message built from the rule (what was refused, the rule, what to do instead), never from the agent's text, and
  writes the refusal as a record on the run. The record is the `GuardDecision` of `ts-0252-zh` once that exists. Until
  then the builder writes the minimum the stage needs (a refusal line on the run's events) and `ts-0252-zh`
  replaces it; the builder says which and keeps one code path.
- The message's wording for a request with no never-list rule behind it is an item decision. It names the tool, the
  reason Claude gave (`decision_reason` if present) and what to do: "ask the person to run this, or take another
  way". It never copies the command text.
- `collide run` (the CLI) is unchanged: its exit 9, "waiting for a person" (Stage 3b), and runs that go on with the
  app closed keep waiting as before (open question 12). The stage names no CLI option for absent; the builder adds
  none.
- Presence does not change what the sandbox or the hook does. It changes only what happens to a request that would
  have asked.
- The Autopilot hook: a function takes the run's origin and returns presence, with `absent` for an Autopilot run. No
  Autopilot exists, so only the unit test calls it with that origin.

## Tests

Write these first:

- Core: presence round-trips on `RunStartParams` and the run record; an old payload reads as `present`; schemas are
  regenerated (`pnpm gen`) and current.
- Host, over fake Claude: a prompt run with presence absent, whose fake sends a `can_use_tool` request, gets a `Deny`
  with the message, no Queue item is made, the refusal is on the run, and the run reaches its end without anyone
  answering.
- The same run with presence present makes the Queue item as today.
- The message never contains the command text from the request's input (a test with a distinctive string in the
  input).
- A closed app does not count: with presence present and no client connected, the request waits (the existing
  behaviour), and no time-out refuses it.
- App unit (`app/test/`, in the style of `loop-page.test.ts`): the launch panel sends presence as chosen, defaults to
  present, and a send-back carries it.
- Browser spec through the fake owner (`app/browser/fake-*.spec.ts`, as `loop.spec.ts` does): choose "Don't wait for
  me", start a run, and the start request carries `absent`.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "Presence"; 0.3 ("When no person is present"); open question 12.
- The refusal's message is built from the rule: "what was refused, the rule, and what to do instead" (0.3).
  ACP drops a deny's message, so there the run's rules in the prompt are the only explanation (`ts-0256-jw`).
- Stage 3c's Loop page holds run approvals today (Stage 9a and 9b carry it on). This item builds there.
- Area: `core` (`owner/run.rs`), `host` (`phases.rs`, `file_run/quick_run.rs`), `app/src/loop/` and `app/src/owner/`
  (the bridge types). No new dependency.
