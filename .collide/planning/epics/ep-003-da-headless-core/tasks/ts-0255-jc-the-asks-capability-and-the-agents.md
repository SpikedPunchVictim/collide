---
id: ts-0255-jc
kind: task
status: done
title: "The asks capability and the Agents page warning"
owners: []
links:
  - { type: blocked-by, to: ts-0254-dc }
---

## Goal

Three capabilities in the adapter's table (0.3, Capabilities): `asks`, `own_sandbox` and `pre_tool_hook` with its
failure mode, and the Agents page's warning for an agent whose `asks` is not `always`. The stage's text names only
`asks` and the warning; 0.3 says Stage 3e also adds `own_sandbox` and `pre_tool_hook` (a gap in the stage's text).
This item builds all three, because they share the table and its schema change.

The per-board acknowledgement at launch is not built here: it comes with the first run adapter for such an agent,
since none runs before Stage 3f (owner, 2026-12-01).

## Success criteria

- **`asks`** is `always`, `configurable`, `never` or `unknown` (a type of its own in `core/src/agent.rs`; the default
  is `unknown`, as a table key left out reads as unknown). `always` means every call that the agent's own settings
  and read-only checks do not allow reaches the host (Claude: `always`; `git status` did not reach the host in
  S14 Q4(a), measured). `configurable` means it asks only for what its config says (opencode, goose, Gemini, from
  their documentation, S14 design); `never` means it runs every call (pi). Claude's adapter says `always`.
- **`own_sandbox`** is a `Support` (Claude: yes, on macOS; the Claude adapter's `capabilities()` in
  `host/src/adapters/claude/mod.rs`). **`pre_tool_hook`** says whether the agent runs a hook before a tool and its
  failure mode: `fails_closed`, `fails_open` or `unknown`. Claude's value is `fails_closed`: with
  `"onFailure": "block"` on the hook entry, which `ts-0249-zx` writes, a missing, crashing or hanging hook refused
  the call; without the key it failed open (`ts-0243-zv`, measured on Claude Code 2.1.334).
- Each is in `CAPABILITY_NAMES` and `support_of`, so a role's `require` can name them. `asks`, which has more
  than two values, reads as `Yes` for `always` and `No` for `never`; the builder states what `configurable` and
  `unknown` read as, and why, as `support_of` does for modes today.
- ACP profiles (`host/src/adapters/acp/profile.rs`, `AcpProfile::capabilities`): `asks`, `own_sandbox` and
  `pre_tool_hook` are `unknown` unless the profile says. No real profile exists until Stage 6b; the builder adds a
  profile field for `asks` so a test profile can claim `never`.
- **The warning.** The Agents page (`app/src/settings/AgentCard.tsx`, `agents-model.ts`) shows a warning on the card of
  an agent whose `asks` is not `always`, in plain words: "This agent may run commands without asking you. Runs with it
  are not held to Collide's asking." The card of Claude shows none. A fake profile whose `asks` is `never` shows it.
  `unknown` shows it, with a line saying the answer is not known yet.
- The schemas, the generated types and the vendored contract fixtures are regenerated; the capability table's tests
  (`core/tests`) list the new names.
- No warning at launch: 0.3 says "on the Agents page and at launch", and the stage lists only the page and the later
  acknowledgement (a gap in the stage's text).

## Tests

Write these first:

- Core: `Capabilities::default()` reads `unknown` for the three; `support_of` answers each name; `CAPABILITY_NAMES`
  has them; a role that `require`s `asks` against an adapter whose `asks` is `never` fails with the existing
  message.
- Host: Claude's table says `asks: always`, `own_sandbox: yes` and `pre_tool_hook: fails_closed`; an ACP profile with
  no claim says `unknown`, and one built by a test with `never` says `never`.
- App unit (`app/test/`, beside the Agents page tests): a card for an agent with `asks: never` shows the warning; a
  card with `always` shows none; `unknown` shows the not-known-yet line.
- Browser spec through the fake owner: the Agents page lists a fake agent with `asks: never` and shows the
  warning, and Claude's card shows none.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The `asks` capability" and the last-but-one criterion; 0.3, Capabilities (the
  `asks` row and the paragraph after the table).
- S14 design read each agent's documentation for `asks`; nothing here measures another agent.
- Stage 3f adds `config_dir` and `proxy_env` to the same table; leave them out.
- Area: `core` (`agent.rs`, the schemas), `host` (`adapters/claude/mod.rs`, `adapters/acp/profile.rs`),
  `app/src/settings/`.

### Built

- `core/src/agent.rs`: two enums, `Asks` (`unknown` default, `always`, `configurable`, `never`) and `PreToolHook`
  (`unknown` default, `none`, `fails_closed`, `fails_open`); `Capabilities` gains `asks`, `own_sandbox` (a `Support`)
  and `pre_tool_hook`; `CAPABILITY_NAMES` is 21 names; `Capabilities::support_of` answers all three. Reads: `asks` is
  `Yes` for `always`, `No` for `never`, `Unknown` for `configurable` and `unknown`; `pre_tool_hook` is `Yes` only for
  `fails_closed`, `No` for `fails_open` and `none`, `Unknown` for `unknown`.
- `host/src/adapters/claude/mod.rs`, `capabilities()`: `asks: always`, `own_sandbox: yes`,
  `pre_tool_hook: fails_closed`.
- `host/src/adapters/acp/profile.rs`: `AcpProfile.asks` (default `unknown`), copied into `capabilities()`.
  `own_sandbox` and `pre_tool_hook` stay `unknown` for every profile.
- The Agents page got no capability from the daemon before, so the one owner method that lists agents' state,
  `ask.usage`, now carries it: `core/src/ask.rs` `AgentUsage.asks` (always written);
  `host/src/ask_usage.rs` `asks_of_kind` and a lookup argument on `usage_of`; `host/src/daemon.rs` `ask_usage` reads
  each id's entry (the repo's file may not set an entry, so the user's layers hold them all) and answers its kind's
  table: Claude Code `always`; ACP, External, an id with no entry and a config with a problem `unknown`.
- `app/src/settings/agents-model.ts`: constants `ASKS_WARNING_LEAD`, `ASKS_WARNING_REST`, `ASKS_UNKNOWN_WORDS`, type
  `AsksWarning`, `AgentCardModel.asksWarning`. `AgentCard.tsx` draws it as a `role="note"` paragraph in the style of
  the app's existing amber flag (`border-waiting/35 bg-waiting/10`), bold lead, rest, and a muted not-known line. No
  warning at launch.
- Regenerated by `pnpm gen`: `schemas/Capabilities.*.json`, `schemas/AskUsageResult.*.json` and the two
  matching sets of `packages/pack-sdk/src/generated/` files. No other vendored fixture holds the table.
- Test fakes: `app/test/support/settings-world.ts` (`AgentsWorld.asks`: `mine` is a fake ACP agent that never asks,
  Claude Code reads `always`, any other `unknown`), and the `asks` key in the other usage rows of `app/test/`.
- Tests. Core: `capability_refusal.rs` (default reads unknown, names, `asks` reads, `own_sandbox` reads,
  `pre_tool_hook` reads, a role that requires `asks` of `never` is refused with the usual message, wire words),
  `agent_events.rs` (21 names, full table round trip, bad words), `ask_protocol.rs` (row says `asks`; a row without it
  is refused). Host: `claude/capabilities.rs` (`claude_always_asks_has_its_own_sandbox_and_its_hook_fails_closed`,
  and the three in the measured-yes list), `acp/adapter.rs` (no claim reads unknown; a profile with `never`),
  `ask_usage.rs` (`each_row_says_what_the_lookup_says_for_its_entry`), `ask_run/test_agent.rs` (two tests through the
  daemon: built-in and user Claude entries `always`; ACP entry and a stranger `unknown`). App: `agents-model.test.ts`
  and `agents-page.test.tsx` (never, configurable, unknown, always, External, usage unreadable);
  `fake-agents.spec.ts` (fake `never` agent warns, Claude and the client do not); `bridge-agents.spec.ts` (real
  daemon: the added ACP entry warns with the not-known line, Claude does not).

Seen red at runtime: with `support_of` lacking the new arms, 8 core tests failed (the `asks`, `own_sandbox`,
`pre_tool_hook` reads, the default reading, the refusal test and the manifest `require` test); with Claude's three
values stubbed to `unknown`, `claude_always_asks_has_its_own_sandbox_and_its_hook_fails_closed` failed; with the
daemon answering `unknown` for every entry, the two `ask.usage` daemon tests failed; with the constants defined and
the warning not built, 8 vitest tests failed (5 model, 3 page). The Rust tests that did not compile before the
change (`asks` on `AgentUsage`, `usage_of`'s new argument) and the "no warning" vitest cases passed trivially and
were not seen red. The two Playwright specs were not run red: they ran once, green,
after the build, in the full `pnpm test`.

### Decisions for the owner

- `ask.usage` carries `asks` (not a new method). Its rows are the only per-agent daemon answer the page reads.
  Alternative: the page derives it from the entry's `kind` in TypeScript, which would copy the adapter's table into
  the app. Recommend the daemon's way.
- `configurable` reads as `Unknown` in `support_of`, not `Yes` or `No`: the agent asks only for what its config says,
  and Collide does not set that config yet, so a role cannot count on it. Alternative: `No`. Recommend `Unknown`
  until a profile sets the config; either refuses a role that requires `asks`.
- `pre_tool_hook` has a fourth word, `none`, for an agent with no hook (the item named three). `fails_open` reads
  `No` for a `require`: a hook that lets a call run when it breaks guards nothing.
- A card with no usage row (the usage could not be read) shows the warning with the not-known line, also on Claude's
  card. Alternative: show none. Recommend leaving it: the page already says the read failed, and no warning would be
  a claim.
- The warning has no card for an External entry: Collide launches nothing for it.
- The fake world gives `mine` (the ACP agent) `never`, so every Agents browser test now has one warning on its page.

### Not done, by design

- No warning at launch, and no acknowledgement at launch: the first run adapter for such an agent comes with
  Stage 3f (`ts-0259-tq` runs real checks only for Claude).
- No real ACP profile claims `asks`: Stage 6b brings the first, from a real run.
- `config_dir` and `proxy_env` are Stage 3f's.

### Review (coordinating agent, 2026-12-04)

- The warning is drawn as mock note 72 was approved: the bold lead, the rest, and the not-known line for `unknown`,
  in the page's existing amber flag style. Nothing at launch (note 73).
- `asks` comes from the daemon on the `ask.usage` row, so the capability table in Rust stays the one source. Kept.
- A card with no usage row (only when `ask.usage` could not be read, which the page already says) warns as not
  known, Claude's card too. Kept: it errs toward the warning, and the words say Collide does not know.
- `configurable` reads `Unknown` to a role's `require`, and a hook that fails open reads `No`. Kept.
