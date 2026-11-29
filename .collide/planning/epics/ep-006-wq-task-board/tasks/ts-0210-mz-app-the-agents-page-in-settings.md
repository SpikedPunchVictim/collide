---
id: ts-0210-mz
kind: task
status: done
title: "App: the Agents page in Settings"
owners: []
links:
  - { type: blocked-by, to: ts-0209-kb }
---

## Goal

Settings gets its Agents page: a card per entry with each field's source, the words for folders, tool kinds, budget
and timeout, Test this agent with the probe, the choice of the ask agent, last use and spend this week, and Claude's
two version chips.

What exists.
- Settings (`ts-0193-gk`), whose Agents tab says "This page arrives with the in-app agent, in Stage 6b."
- `core/src/agent_layers.rs` (`AgentView` with each field's layer) and `core/src/settings.rs` (agent entries, the
  checks, `ask.agent`, `ask.budget_usd`, `ask.timeout_s`); `config.get` and `config.set`, which take
  `agents.<id>.<field>`.
- The notice for a repo budget an ACP agent cannot enforce: on the wire, not shown (`ts-0105-jv`).
- `daemon.agent_versions` (`host/src/claude_versions.rs`, `ts-0068-wx`): the version in use and the published one.
- `ask.test`, the probe and the acknowledgement (`ts-0209-kb`); the listener port in the ask record (`ts-0208-dx`);
  the ask records (`ts-0201-us`). The results of `ts-0198-tf`.
- The mock: `agentsHtml`, `agentCardHtml`, `testAgent`, `pickAskAgent`; notes 55 and 56. S6's Agents page
  (`src/ui/Settings.tsx`).

What this adds.
- A card per entry, for Claude Code, ACP and External (note 55): each field with its layer; the folders and tool
  kinds in words ("starts in this folder", or "can read only" if `ts-0198-tf` showed reads confined), and for an
  ACP agent that its own settings decide what it can really do; budget and timeout with their sources and "budget:
  Claude Code only; ACP and External agents get a timeout only"; the repo-budget notice; Details.
- The choice of the ask agent (`ask.agent`); adding an ACP or External entry, and removing one, through
  `config.set`; a settings error shown with its text.
- Last use and spend this week per entry, from the ask records, through one new read method.
- Claude's two version chips, from `daemon.agent_versions`.
- Test this agent (note 56): the result's fields, the failure text, and the probe. A red result shows its words and
  Acknowledge; the ask box shows a standing warning while a red agent is in use. A port an ACP agent opened is named.

## Success criteria

- Over a fake owner: each field shows its layer; the budget and timeout words are on the page.
- Test this agent against a fake agent reports the endpoint reached, the time to the first tool call, and the cost
  or "not reported"; each failure of the test names its cause; a red result offers Acknowledge, which records it.
- Choosing the ask agent writes `ask.agent`; the ask box names it.
- Last use and spend this week show from records; the version chips show from `daemon.agent_versions`.
- In a browser, through the bridge, an ACP entry pointing at the fake ACP child is added and tested.
- `pnpm test` and `cargo test --workspace` pass.

## Tests

Write these first.
- `app/test/`: the cards, the layers, the words, the choice, add and remove, the errors, Test and its failures, the
  red result and Acknowledge, the standing warning, the version chips, last use and spend.
- `host/tests/`: the usage method over records on a temp root, with a week's boundary.
- `app/browser/`: add an ACP entry and test it, over the fake ACP child.
- The S6 ports, to this page's save model: `agent.test.ts` "settings actions"; `agent-ui.test.tsx` "an edit marks
  the settings unsaved and the ask box names the chosen agent"; `mcp.test.ts` "settings endpoint" as `config.set`
  and `config.get` round trips, and as the settings checks' texts (a bad budget, a missing folder, External as
  the ask agent, a bad env line).

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.7: agent entries and the Agents page (layers, words, Test, the probe, last use and spend). 0.3: Two version
    chips. Stage 6b: The Agents page; Success Criteria (the Agents page). Part L.
- Builds on `ts-0193-gk` (Settings), and names it. Carried: `ts-0105-jv`'s notice.
- **Decision for the item, with a recommendation: the usage method.** Recommend `ask.usage`, answered by the daemon
  from the records: per entry, the last use and the spend of the last seven days, with the cost's quality. The
  shell passes it on unchanged. Alternative: fields on `config.get`'s agent rows; it mixes records into settings.
- **Owner's choice, recommendation taken (2026-11-24): a settings change on this page.** Recommend each field written
  with `config.set` when it is set, as the Secrets tab of `ts-0193-gk` writes a secret, with no unsaved state.
  Alternative: S6's unsaved state and one Save.
- Area: `app/src/components/settings/` (a new agents part), `app/src/components/ask/`, `core/src/ask.rs`,
  `host/src/daemon.rs`, the shell, the generated files, `app/test/`, `app/browser/`.
- Dependencies: none new.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test
  that runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to
  a temp root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. Keychain writes go through `MemorySecretStore` (`host/src/secret_store.rs`),
  never the login keychain. Browser tests run the installed Chrome with a temp profile (`app/browser/support/
  chrome.ts`), and the bridge's daemon on a temp root (`app/browser/support/world.ts`), with fake agents only. A test
  never stubs or bypasses a safety gate: the real-agent opt-in, the confinement probe, `env_clear`.
- Stage 6b item (revision 26 scope, split 2026-11-24). Items of Stage 6b run one at a time, in id order, because they
  share `app/`, `core`, `host` and the generated files. No builder runs `tauri build`.
- Nothing here runs a real `claude`, `opencode` or any model, or spends money.
- Owner decisions (2026-11-24): the owner took the recommendations at the split.

### Built

What changed, by file and symbol:

- `core/src/ask.rs`: `AskMethod::Usage` (`ask.usage`; an ask method, not an owner `Method`) with `AskUsageParams`,
  `AskUsageResult`, `AgentUsage`, `AgentTestState` and `Listening`.
  `core/src/schema.rs` registers the params and the result.
  `core/src/agent_layers.rs`: `external_ask_agent_text`, the words for an External entry named as the ask agent.
- `host/src/ask_usage.rs` (new): `usage_of`, `WEEK_MS`. `host/src/ask_test.rs`: `LastTest`, `last_test`, `read_last`
  (`last_result` and `last_probe` behave as before: an unreadable record is red). `host/src/daemon.rs`: the `ask.usage`
  arm and `ask_usage`; `ask_agent` uses `external_ask_agent_text`.
- `host/src/config_get.rs`: `config.get` with the key `agents` lists every agent's entries (`narrow`). `config.set`
  takes `agents.<id>` (an object adds a whole entry, null removes one) and `agents.<id>.<field>` for the editable
  fields (`set_agent`, `EDITABLE_AGENT_FIELDS`: command, args, model, config, read, tools, timeout_s, budget_usd, env;
  null clears). `kind` and `secrets` stay a hand edit of the file. A write with no `board` goes to the user's own file.
  The built-in id is not removed or added again, an id `ask.agent` names is not removed, and an External entry is
  refused as `ask.agent` (`refuse_external_ask_agent`). `write_user_value` takes the edit as a closure.
  These are what the item's "add and remove entries" and "each field written with `config.set`" need; I did not stop
  for them.
- `app/src-tauri/src/shell.rs`: the `AskMethod::Usage` arm (checks the params, forwards unchanged), and `ask_start`
  answers the window with the daemon's `AskStartResult`.
- `app/src/ask/model.ts` (`AskRun.withheld`, `ask/withheld`), `controller.ts` (reads the answer to `ask.start`),
  `AskBox.tsx` (`confinedWords`, `warningOf`, the standing warning).
  `app/src/owner/methods.ts`: `ask.start` and `ask.usage`.
- `app/src/settings/`: `agents-model.ts` (pure words and rules), `agents-controller.ts` (`createAgents`: `load`,
  `setField`, `add`, `remove`, `pick`, `test`, `acknowledge`), `useAgents.ts`, `AgentsTab.tsx`, `AgentsPanel.tsx`,
  `AgentCard.tsx`, `AddAgentWindow.tsx`, `ConfirmWindow.tsx`; `SettingsPage.tsx` mounts `AgentsTab` in place of the
  placeholder. The folder is `app/src/settings/`, not `app/src/components/settings/` as the Area line says.
- Test support: `test/support/settings-world.ts` (`AgentsWorld`, `agentsWorld`) and the `agents` world in
  `test/support/worlds.ts`. `browser/fake-settings.spec.ts`: the "arrives in Stage 6b" test is removed.
- Generated by `pnpm gen` (run twice, the second run changed nothing): `schemas/AskStartResult.{input,output}.json`,
  `schemas/AskUsageParams.{input,output}.json`, `schemas/AskUsageResult.{input,output}.json`, and in
  `packages/pack-sdk/src/generated/`: `AskStartResult.{input,output}.ts`, `AskUsageParams.{input,output}.ts`,
  `AskUsageResult.{input,output}.ts`, `index.ts`.

The `ask.usage` shape. Params: `{ agents: [id, ...] }`, the ids the page shows. Result: `{ agents: [AgentUsage] }`,
one per id asked, in order. `AgentUsage` is `{ agent, last_used_ms?, asks_this_week, spend_usd?, spend_quality,
listening?, test }`. `last_used_ms` is when the entry's latest ask ended, absent when it has none.
`asks_this_week` counts asks that ended in the last 7 days (inclusive). `spend_usd` adds the USD cost of those that
reported one and is absent when
none did, never 0. `spend_quality` is `exact` (every ask of the week reported a USD cost), `partial` or `unreported`.
A cost in another currency counts as not reported. `test` is `{ probe, at_ms?, result?, unreadable? }`: `probe` is
`not tested` when there is no record, and an unreadable record reads `red` with `unreadable: true`, never green.
A test is an ask, so it counts in the last use and the spend.
`listening` is `[{ address, port }]`, the `listeners.found` of the entry's latest ask whose record has a `listeners`
object (`host/src/ask_usage.rs`: `listening_in`, `listening_of`; a Claude record has `listeners: null` and is passed
over). It is left out when nothing was found. A check with a `problem` did not look and has an empty `found`, so it
names no port and the window never says "found nothing" from it.

Listening words (`listeningWords` in `app/src/settings/agents-model.ts`, drawn by `AgentCard.tsx`): "Opened a port on
its last ask: 127.0.0.1:4096" or "Opened ports on its last ask: 127.0.0.1:4096, port 8080 on every address" (address
`*` is "on every address"). The card says nothing when there is none, and nothing for an External entry.

The warning's words (`warningOf` in `app/src/ask/AskBox.tsx`). When the box opens, and at each ask, it reads its
agent (`readAgent` in `app/src/ask/controller.ts`): `ask.usage` for the agent's probe and `config.get` of
`agents.<id>.acknowledged_unconfined` for the date (only a `YYYY-MM-DD` is kept). No wire change. `AskState.standing`
holds `{ agent, confinement, acknowledgedOn }` (the review's four values, below). The box shows a note, and
drops its sentence that the agent cannot write or run commands, in these cases:
  - red and acknowledged: "<id> is not confined: its own settings let it write and run commands. You acknowledged
    this at <date>." (the mock's words);
  - during a run the daemon withheld (`run.withheld`, a second source): the same words, with the date only when the
    standing read knows it, else "You acknowledged this.";
  - red and not acknowledged: "<id> is not confined: its own settings let it write and run commands. Acknowledge it in
    Agents before you ask." (the daemon refuses that ask);
  - the usage could not be read, or has no row: "Collide could not check whether <id> is confined." The box does not
    claim confinement it did not check.
The review changed which entries keep the box's sentence (below). The note's label is "Whether this agent is confined".

Words I wrote because neither the
mock nor the plan has them: the Remove window ("Remove <id>?", "Its entry is deleted from your own settings. The asks it
already answered are kept."), "Removed <id> from your settings.", "Test state unknown", and the notice "Collide could
not read the usage and the tests: ...". The red flag, the Acknowledge window, the picker, the add window and the
status words are the mock's.

Tests added. Each was written before its code and seen to fail for the right reason, except the Playwright specs, which
I wrote after the page and which would have failed on the placeholder:

- `core/tests/ask_protocol.rs` (renamed to `the_four_methods_are_start_cancel_test_and_usage`, plus 3 usage tests):
  failed to compile, the types did not exist.
- `host/tests/ask_usage.rs` (12), `host/tests/adapters/claude/ask_run/test_agent.rs` (5 `usage_*`): failed to compile,
  no module and a non-exhaustive match.
- `host/tests/config_agents_write.rs` (21): 14 failed with "is a field of an agent entry". `config_set.rs` and
  `config_agents.rs` updated (bare `agents` is now listed, not "not found").
- `app/src-tauri/tests/rpc.rs` (3): failed to compile (non-exhaustive match), and the `ask.start` answer test expected
  `{ withheld: true }`.
- `app/test/ask-model.test.ts` (3), `ask-controller.test.ts` (2), `ask-ui.test.tsx` (4): 8 failed first.
- `app/test/agents-model.test.ts` (46), `agents-controller.test.ts` (31), `agents-page.test.tsx` (30): failed on the
  missing modules. After a first browser run showed a test that did not run left no words (the daemon keeps no record
  of it), I added two controller tests (one failed first) and `testErrors` now takes the answer's `failure`.
- `app/browser/fake-agents.spec.ts` (12) over the `agents` world, and `app/browser/bridge-agents.spec.ts` (3) over the
  real daemon on a temp root with fake Claude: add, edit, refuse, pick, remove, a green Test with its use line.
  A red Test over the real daemon is covered by the host tests and the fake page, not by a bridge spec.
- Follow-ups, each test written first and seen to fail: `core/tests/ask_protocol.rs` (1, the port named and the field
  left out), `host/tests/ask_usage.rs` (6 more, 18 in all: found ports, none, every check with a problem, the latest
  ask with a `listeners` object wins, a Claude record is passed over; the 3 positive ones failed against a stub),
  `agents-model.test.ts` (3) and `agents-page.test.tsx` (2) for the port words and card (4 failed first),
  `ask-controller.test.ts` (7: reads `ask.usage` for the named agent, red with a date, red with none, green and not
  tested are ok, unreadable or no row is unknown, a non-date is dropped, read again at each ask) and
  `ask-ui.test.tsx` (8: idle red acknowledged, idle red not acknowledged, green and not tested, not read yet, failed
  read, during a withheld run with and without the date, once not twice, plain text); 13 failed first.
  `browser/fake-ask.spec.ts` (1: an idle box warns with the date) over the new `field-ask-red` world
  (`askWorld(confinement)`, `askRedWorld` in `test/support/ask-world.ts`; the `ask.usage` handler is in every ask
  world).
- Generated by `pnpm gen` for the ports (run twice, the second run changed nothing): `schemas/AskUsageResult.{input,
  output}.json` and `packages/pack-sdk/src/generated/AskUsageResult.{input,output}.ts`.
- The ports of S6's `agent.test.ts` and `mcp.test.ts` checks are in `agents-model.test.ts`,
  `agents-controller.test.ts` and `config_agents_write.rs`.

Checks, in order, after the follow-ups: `cargo build --workspace` ok; `cargo clippy --workspace --all-targets -- -D
warnings` clean; `cargo clippy -p collide-app --features test-bridge --all-targets -- -D warnings` clean; `cargo fmt
--all --check` clean; `cargo nextest run --workspace --no-fail-fast` 5571 passed, 1 skipped; `pnpm typecheck` clean;
`cd app && npx vitest run` 73 files, 1691 passed; `playwright test fake-` 203 passed;
`playwright test bridge-agents bridge-ask settings.spec bridge-describe bridge-lens bridge-tools` 25 passed.
No formatter for TS is
installed in the repo, so the TS files are formatted by hand; every added line in `.rs`, `.ts`, `.tsx` and `.md` is 120
characters or fewer.

Decisions: `ask.usage` is an ask method; its params carry the ids so the daemon needs no agent list. Agent writes go to
the user's file with no `board`; a repo-layer write is still refused. The page's `<board root>` reads "the board's
folder". Add writes `{ kind: acp, command, args?, read: ["<board root>"], tools: [read, search] }` or
`{ kind: external }`. Version chips are the loop page's `versionChips` on the `claude` card. The repo-budget notice is
the daemon's own notice string on the card. Acknowledge is offered only for a `red` probe, and the controller checks it
again before it writes.

Open questions and carries:

- `ask.test` takes no board; the daemon uses the board last marked by `board.pick` (the window records it on open and
  choose; left as is). A window that never picks gets "no board is open; open a folder first" from Test.
- "Agents…" on the refusal is not built: the Ask box cannot open Settings on the Agents tab with the existing
  navigation. `Frame` keeps its Settings-open state inside (`useState`), `SettingsPage` has an
  internal default tab and no initial-tab prop, and `App` passes the box neither. It needs an `onOpenAgents` prop on
  `AskButton`/`AskBox`, a way for `App` to open Frame's Settings, and an initial-tab prop on `SettingsPage`.
- A running withheld ask whose standing read failed shows the no-date form, by the coordinator's answer.

### Reviewed

- The box's sentence that the agent cannot write or run commands stood before the read, and for an ACP entry never
  tested, whose own settings decide. `Standing.confinement` is now `confined` (a green test, or a Claude entry never
  tested, whose pinned line has no write or command tool), `unchecked` (any other entry never tested), `red` or
  `unknown`. Only `confined` keeps the sentence (`claimOf` in `AskBox.tsx`); `unchecked` says "Its own settings
  decide what it can do without asking: Test shows it.", the card's words; before the read the box claims nothing.
  Tests first in `ask-controller.test.ts` and `ask-ui.test.tsx` (9 failed, then 71 of 71).
- The first pass left two of the item's pieces out, now built: the port an ACP agent opened (plan 0.3, An ACP
  agent's listener), as `AgentUsage.listening` and the card's words; and the standing warning outside a run, with the
  date of the acknowledgement, as the mock draws it.
- Carries: "Agents…" on the not-confined refusal (needs a way for the box to open Settings on its Agents tab);
  `ask.test` against a board the window shows but never picked.

