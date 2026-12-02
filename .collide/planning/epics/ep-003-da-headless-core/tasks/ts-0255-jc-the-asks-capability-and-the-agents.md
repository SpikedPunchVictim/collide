---
id: ts-0255-jc
kind: task
status: ready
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
