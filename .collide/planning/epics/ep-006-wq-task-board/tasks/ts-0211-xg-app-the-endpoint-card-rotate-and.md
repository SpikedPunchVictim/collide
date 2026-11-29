---
id: ts-0211-xg
kind: task
status: done
title: "App: the endpoint card, Rotate and the snippets"
owners: []
links:
  - { type: blocked-by, to: ts-0210-mz }
---

## Goal

The Agents page gets the endpoint card: the URL, whether a window is connected, the last call, the masked token with
Reveal, Copy and Rotate, and snippets for external clients, generated from the real endpoint and token.

What exists.
- `ui_tools.token` and `ui_tools.rotate`, answered in the shell (`host/src/ui_tools.rs`); Rotate ends every client
  of the old token (`rotating_ends_every_client_of_the_old_token`). The listener, the port and its failure text
  (`ts-0199-xz`).
- The Agents page (`ts-0210-mz`). The mock: `endpointHtml`, `snipText`; note 57. S6's snippets (`src/ui/
  Settings.tsx`), which had no token.

What this adds.
- The card: the URL; whether a window is connected; the time and tool of the last call; each external client's
  name from its `initialize`, shown as unverified with the time last seen; a port in use, with its text.
- The token masked, with Reveal, Copy and Rotate. Rotate asks first and names the clients seen; after it, every
  snippet shows the new token.
- The snippets, generated: `claude mcp add --transport http collide <url> --header "Authorization: Bearer
  <token>"`, a JSON `mcpServers` block, an opencode `mcp` block, and the URL with the token as its last path segment.
  Beside Rotate: a pasted snippet puts the token in a file Collide does not control. Collide writes to no agent's
  configuration.
- The endpoint keeps the last call and the clients seen, read by the window through one new `ui_tools.*` method.

## Success criteria

- A snippet's URL and token, parsed out of each of the four snippets, are used against the endpoint over loopback,
  and each works: `initialize`, `tools/list`, and a `tools/call` that reaches a fake window.
- After Rotate, each snippet shows the new token, and the old token is refused.
- An `initialize` with a client name shows that name as unverified, with its time.
- Over a fake owner: the card, the mask, Reveal, Copy, the Rotate prompt naming the clients, and the note.
- `cargo test --workspace` and `pnpm test` pass.

## Tests

Write these first.
- `app/src-tauri/tests/`: the four snippets generated, parsed and used over loopback; Rotate; the client name.
- `app/test/`: the card over a fake owner.
- The S6 port: `agent-ui.test.tsx` "shows the endpoint and the copy-paste snippets for an external agent, as text".

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.2: the endpoint token (rotatable, Bearer or path segment). 0.7: Endpoint card; Snippets for external clients.
  - Stage 6b: The Agents page (the endpoint card with Rotate; the snippets); Success Criteria. Part L.
- **Decision for the item, with a recommendation: where snippets are made.** Recommend the window, from the URL and
  token `ui_tools.token` returns, in one TS module the tests import. Alternative: the shell; the token would then
  cross the wire inside four strings rather than one.
- **Decision for the item, with a recommendation: the status method.** Recommend `ui_tools.status` (window
  connected, last call, clients seen), answered in the shell like `ui_tools.token`. Alternative: events pushed on
  each call; noisier.
- Area: `host/src/ui_tools.rs`, `core/src/ui_tools.rs`, the shell, `app/src/components/settings/`, the generated
  files, `app/test/`, `app/src-tauri/tests/`.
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

Test placement moved, as the coordinator set it: the four-snippet loopback test is not in `app/src-tauri/tests/`. It
is the bridge Playwright spec `app/browser/bridge-endpoint.spec.ts`. The Rust tests cover `ui_tools.status`, Rotate and
the client name from `initialize`; Vitest covers the snippet module and the card.

**What changed, by file and symbol**

- `core/src/ui_tools.rs`: `UiToolsMethod::Status` (`ui_tools.status`; in `ALL` after rotate, with params and result
  schemas); new `UiToolsStatusParams`, `UiToolsStatusResult`, `LastCall`, `ClientSeen`; consts `MAX_CLIENTS_SEEN` (20)
  and `MAX_SEEN_TEXT_CHARS` (64); `UiToolsTokenResult` gained the optional `url`. `core/src/schema.rs` registers the two
  new types.
- `host/src/ui_tools.rs`, `UiToolsEndpoint`: keeps `last_call`, `clients` (newest first, bounded) and `problem`.
  `tool_call` records the last call after the name check and before the window check; refused calls (401, 403) never
  reach it. `dispatch` of `initialize` calls `note_client` for an external client only (an ask's `initialize` is not a
  client seen). `plain()` makes a client's or tool's text safe: control characters become spaces, trimmed, cut to 64
  characters, dropped when empty or not a string. `set_problem`; `set_port` clears it. The token answer carries the
  URL (`http://127.0.0.1:<port>/mcp`), absent while the port is 0. No guard changed.
- `app/src-tauri/src/shell.rs`: `Shell::set_endpoint_problem`, `ShellHandle::set_endpoint_problem`.
  `app/src-tauri/src/endpoint.rs`, `EndpointServer::start`: a bind failure is handed to the shell as the problem text,
  so the card shows a port in use with its text. The app and the bridge both start the listener this way.
- `app/src/owner/methods.ts`: `ui_tools.status` in `UI_TOOLS_METHODS`.
- `app/src/settings/endpoint-snippets.ts` (new): `SNIPPETS`, `snippet(kind, url, token)`, `maskToken`.
  `endpoint-model.ts` (new): `lastCallWords`, `clientName`, `lastSeenWords`, `rotateClients`. `endpoint-controller.ts`
  (new): `createEndpoint` (`load`, `refresh`, `reveal`, `choose`, `rotate`). `useEndpoint.ts` (new): mounts it and reads
  the status every 2 s. `EndpointCard.tsx` (new) and `EndpointTab.tsx` (new). `AgentsTab.tsx` renders the card under
  the agents. `app/src/firstrun/CopyButton.tsx`: optional `label` (the accessible name).
- Test support: `app/test/support/snippet-parse.ts` (new; reads the URL and the token out of each snippet the way a
  client does; shared by Vitest and the bridge spec), `app/test/support/settings-world.ts` (`AgentsWorld` answers the
  three `ui_tools.*` methods), `app/browser/fake/main.tsx` (`collideFake.refuseRotate`),
  `app/test/owner-methods.test.ts` (four ui_tools methods).
- Generated, after `pnpm gen` twice (the second run changed nothing). Modified: `schemas/UiToolsTokenResult.input.json`,
  `schemas/UiToolsTokenResult.output.json`, `packages/pack-sdk/src/generated/index.ts`,
  `packages/pack-sdk/src/generated/UiToolsTokenResult.input.ts`, `.../UiToolsTokenResult.output.ts`. New:
  `schemas/UiToolsStatusParams.{input,output}.json`, `schemas/UiToolsStatusResult.{input,output}.json`,
  `packages/pack-sdk/src/generated/UiToolsStatusParams.{input,output}.ts` and `UiToolsStatusResult.{input,output}.ts`.
  `pnpm gen:ui-tools` was not needed: the UI tools' manifest did not change.

**`ui_tools.status`**: params `{}`. Result, camelCase, answered by the shell like `ui_tools.token`:
`{ window: bool, lastCall?: { atMs, tool, caller }, clients: [{ name, version?, atMs }], problem?: string }`.
`caller` is `external` or the ask's name. `clients` is newest first, at most 20, one entry for a name and version.
`problem` is the listener's failure text, until a port is bound. Rotate keeps the clients seen.

**The snippets** (the window makes them from `url` and `token`; `<url>` is `http://127.0.0.1:<port>/mcp`):

- Claude Code: `claude mcp add --transport http collide <url> --header "Authorization: Bearer <token>"`, one line.
  A token outside `[A-Za-z0-9._~+/=:-]` makes the header one single-quoted word (`'\''` for a quote).
- JSON: `JSON.stringify` of `{"mcpServers":{"collide":{"type":"http","url":<url>,"headers":{"Authorization":
  "Bearer <token>"}}}}`, two-space indent.
- opencode: the same with `{"mcp":{"collide":{"type":"remote",...}}}`; no `enabled` key (the mock wins over S6).
- Address only: `<url>/<encodeURIComponent(token)>`.
- Shown with the masked token (first 3, 18 bullets, last 4; a token under 16 characters is bullets only) until
  Reveal. Copy copies the real one.

**Tests added**

- Rust: `core/tests/ui_tools_protocol.rs` (status shapes, url round trip); `host/tests/ui_tools.rs` (15 tests: last
  call, tool name plain and capped, refused calls not recorded, client seen with time, same client moves up, hostile
  names, bounded at 20, ask `initialize` not recorded, Rotate keeps clients, problem until a port, token answer URL,
  bad params); `app/src-tauri/tests/rpc.rs` (2); `app/src-tauri/tests/endpoint.rs` (7, over the socket).
- Vitest: `endpoint-snippets.test.ts` (26, each snippet parsed back to the same URL and token, 15 awkward tokens in
  all four formats), `endpoint-controller.test.ts` (12), `endpoint-card.test.tsx` (21, with S6's "shows the endpoint
  and the copy-paste snippets for an external agent, as text" ported into it).
- Playwright: `fake-agents.spec.ts` (6 new), `bridge-endpoint.spec.ts` (3 new): the four snippets parsed from the
  page and used over loopback (`initialize`, `tools/list`, a `tools/call` the page answers), Rotate, the new token in
  all four, the old token refused (401) in all four, a markup client name shown as text, and the token in no log.
- Failed first: the core and Vitest tests were run before the code and failed (missing modules, missing variants, a
  wrong parse). The host and app-tauri tests were written before the implementation and did not compile against it
  (missing items), which is red but not a run. The Playwright specs were written after the card and passed on the
  first run; they assert behaviour that did not exist before, but I did not run them red.

**Checks** (one at a time)

- `cargo build --workspace`: ok. Both `cargo clippy` commands: no issues. `cargo fmt --all --check`: clean.
- `cargo nextest run --workspace --no-fail-fast`: 5597 run, 5597 passed, 1 skipped, 474 s. No flake this run.
- `pnpm typecheck`: clean. `cd app && npx vitest run`: 76 files, 1753 passed.
- Playwright: `fake-agents` 18 passed, `bridge-endpoint` 3 passed, `bridge-agents` 3 passed, `fake-settings` 12 passed
  (36 in one run, 1.8 min).
- Added lines scanned: none over 120 characters in `.rs`, `.ts`, `.tsx`, `.md`.

**Decisions made**

- `ui_tools.token` now also returns `url` (optional): decision 1 says the window builds the snippets from the URL
  and token that call returns, and it returned no URL. This is a wire change that the decision implies.
- A port in use reaches the window through `status.problem`, set by the shell when the bind fails.
- A client is known only by its `initialize`, so "last seen" is the time of its last `initialize`. The mock's
  per-client call counts are not kept.
- The last call includes an ask's calls (named by the ask) and a call that found no window open.
- The card is a separate controller from the agents one, so the agents tests need no `ui_tools.*` handlers. It adds
  no `role="status"`: Rotate's result is a plain paragraph under the buttons.
- Not changed, for the record: the endpoint does not percent-decode a path-segment token. The token is hex, so the
  Address form works; a snippet for a token that needed escaping would not authenticate. The guards were not touched.

### Reviewed

- The optional `url` on `ui_tools.token` is accepted: decision 1 has the window build the snippets from the URL and
  token that call returns, and it returned no URL.
- A path-segment token is not percent-decoded by the endpoint. The token is hex, so `encodeURIComponent` leaves it as
  it is and the Address form authenticates; nothing to change while tokens stay hex.
- The clients seen are capped at `MAX_CLIENTS_SEEN` and their names cleaned of control characters and cut, the card
  draws them as text marked unverified, and the 2 s poll of `ui_tools.status` stops when the card unmounts.
