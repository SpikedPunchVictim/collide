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

### Built

- `core/src/presence.rs` (new): `Presence` (`present`, `absent`; snake case on the wire, default `present`),
  `RunOrigin` (`person`, `autopilot`) and `presence_for_origin` (the Autopilot hook: `absent` for an Autopilot run,
  `present` for a person's; only a test calls it with `autopilot`), and the pure `refusal_message(request)`: what was
  refused, the rule, what to do instead. The tool name is cut to plain characters (letters, digits, `_ - . :`, at most
  64). The reason Claude gave (`PermissionRequest.reason`, from `decision_reason`) is put on one line and cut at 200
  characters, and is left out whole when it holds any text of the request's input (a string of four characters or
  more, at any depth), so the command text never reaches the message.
- Owner protocol (`core/src/owner/run.rs`, `core/src/owner/queue.rs`, `core/src/schema.rs`): `RunStartParams.presence`
  (default `present`, so an old payload is `present`), `RunRecordResult.presence` (default `present`),
  `RunGuardParams.presence` (the launch's own, optional) and `RunGuardResult.presence` (the launch-facts method of
  `ts-0246-ft` now returns it), and `QueueAnswer::Reprompt.presence` (optional). `Presence` is in the schema registry.
  `pnpm gen` was run: `schemas/` and `packages/pack-sdk/src/generated/` are in step.
- Host: `host/src/file_run.rs` (`RunContext.presence`, stored with `#[serde(default)]`; `Begin.presence`;
  `FileRuns::presence_of`, read from a small map apart from `live` so a phase's watcher never takes a run's lock, which
  a start holds while it waits on that watcher), `host/src/file_run/quick_run.rs` (a launch's presence),
  `host/src/file_run/reprompt.rs` (a send-back's own presence, else the run it follows), `host/src/daemon.rs`
  (`run.record` and `run.guard` fill it; `PhasesConfig.presence_of` is wired to `FileRuns::presence_of`),
  `host/src/guard_mode.rs` (`facts` takes the launch's presence). A run started from a file (`collide run`) is
  `present`.
- `host/src/phases.rs`: `PresenceOf`, `PhasesConfig.presence_of`, and in `pump_feed` a request of a run whose presence
  is `absent` goes to `Phases::refuse_permission` instead of `ask_permission`. It answers `Deny` with `refusal_message`
  through the session (the write goes out unawaited, as every write of the watcher does), makes no Queue item and
  starts no wait. The refusal is written by the one function `Phases::record_refusal`: a `permission.requested` event
  by the agent and a `permission.answered` event with answer `deny` whose actor kind is `workflow` (the daemon's own,
  not a person's). `ts-0252-zh` replaces `record_refusal` with the run's `GuardDecision`; nothing else writes it.
- `host/src/owner_client.rs`: `OwnerClient::close`, which ends the connection from the client's side (the test of a
  closed app uses it).
- App (`app/src/loop/`): `types.ts` (`Presence`), `state.ts` (`presence`, `presence_chosen`), `loop.ts` (`setPresence`;
  a launch and a send-back both send `presence` from the page's state, always), `PromptBox.tsx` (a checkbox "Don't wait
  for me" under the mode, off by default, with "Asks are refused and the run goes on." under it, as note 75 of the
  mock draws it), `LoopPage.tsx`. Existing exact-match expectations of `run.start` and the send-back in
  `app/test/loop-page.test.ts`, `app/browser/fake-budget.spec.ts` and `fake-guard.spec.ts` now carry `presence`.
- Tests: `core/tests/presence.rs` (15), `host/tests/adapters/claude/presence.rs` (11), and `presence: None` added to
  the callers of `facts`, `RunGuardParams` and `QueueAnswer::Reprompt` in `guard_mode.rs`, `reprompt.rs` and
  `discard.rs` (`quick_run.rs` `start_params` has the default); `app/test/loop-page.test.ts` (6 new in "the presence
  of a prompt") and `loop-view.test.tsx` (2 new); `app/browser/fake-presence.spec.ts` (3 specs, worlds `two-boards`
  and `run-cost`).
- Seen red at runtime: the host tests with `phases.rs` still asking whatever the presence (six failed after 30 s, the
  run still `Running`: the four absent-run tests and the two send-back tests; the present, closed-app, no-presence-named
  and file-run tests were green, as they should be); the six new loop-page tests and the changed exact-match ones, and
  the two view tests, with the page's state in place and nothing sent or drawn yet. With a temporary mutation (then
  restored): `refusal_message` not leaving out a reason that holds the command (core
  `a_reason_that_repeats_the_command_is_left_out` and host
  `the_message_never_holds_the_command_text_even_when_the_reason_repeats_it` failed), and `facts` ignoring the launch's
  presence (host `the_launch_facts_say_the_presence_a_launch_would_record` failed). Not seen red: the core wire and
  schema tests (written with the types) and the Playwright specs.
- The closed-app test closes the only client, watches for two seconds (a poll with a deadline, not a bare sleep) that
  the request is still queued and nothing answered it, connects again and allows it. The two seconds cannot show that a
  30 s time-out is absent; they show that nothing refuses on the client going away, which is the only code path that
  could (there is no time-out in the code).

### Decisions for the owner

- The refusal's record, until `ts-0252-zh`: the existing `permission.requested` and `permission.answered` events, the
  second with actor `workflow`, no new event kind. Alternative: a `permission.refused` kind with the message, which
  needs a catalogue entry, a stage and a schema. Recommendation: keep this; `GuardDecision` is the real record.
- The message for a request with no never-list rule behind it: "`<Tool>` was refused. Rule: no person is present for
  this run, so a request that would ask is refused. Reason given: `<reason>` Instead: ask the person to run this, or
  take another way." The reason is Claude's own `decision_reason` text for a request a hook sent to ask, which is not
  the agent's text, but it is untrusted: it is cut, put on one line and dropped when it repeats the input.
  Alternative: never repeat the reason. Recommendation: keep it, it is what the person would have seen.
- The page always sends `presence` with a launch and with a send-back (it does not leave it out when off, as the guard
  mode does), so a send-back of an `absent` run with the box unchecked is `present`: the page's choice is the choice,
  as the budget is. Alternative: send it only when on. Recommendation: keep.
- `presence_for_origin` takes only the origin, as the item says, and says nothing of the launch's choice. Stage 11
  combines them (an Autopilot run is `absent` whatever the person chose). Alternative: take the chosen presence too.
- `RunRecordResult.presence` is always on the record (default `present`), not optional like the guard mode: a run from
  before was `present` in fact, so there is nothing to say it is unknown.
- `run.guard` takes the launch's presence and answers it back (`present` when none), so the launch panel and
  `run.preview` can show it with the mode. Nothing in the app reads it yet.

### Not done, by design

- A request that was pending when the daemon restarted, for a run that is `absent`, is queued again when the session is
  rebuilt (`keep_permission_items` in `Phases::new` has no link to answer through). Refusing it needs the link of the
  rebuilt phase: a later item that no item of Stage 3e names yet.
- A host request (`ts-0253-et` applies the same rule) and ACP's dropped deny message (`ts-0256-jw`).
- `GuardDecision` in place of `record_refusal`: `ts-0252-zh`.
- Any CLI option for `absent` and any change to `collide run`: none by design (open question 12).
- Showing a refusal on the Loop page: the page shows nothing of it yet; Stage 9a's run cards carry it on.
