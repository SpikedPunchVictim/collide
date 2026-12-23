---
id: ts-0202-ab
kind: task
status: done
title: "Window: the tools, the manifest and tools/call into the reducer"
owners: []
links:
  - { type: blocked-by, to: ts-0201-us }
---

## Goal

The window answers an agent's `tools/call`: the five tools of 0.11 are defined in TypeScript, the shell lists them
from a generated manifest, and each call becomes a typed reducer action on the Tasks page's real state. S6's reducer and
tool tests are ported.

What exists.
- `app/src/ui/` (`ts-0042-vn`): `actions.ts`, `reducer.ts`, `state.ts`, `validate.ts`. Every tool is a reducer
  action with a snapshot Undo, its input validated against the live state, with the 0.9 limits. 27 tests in
  `app/test/ui-reducer.test.ts`. The reducer still takes Tracks, and `GROUP_BYS` lacks `category`.
- `core/src/ui_tools.rs` `ToolManifest` and its check; `fixtures/ui-tools/manifest.json`. `build_shell` passes an
  empty manifest. The shell answers `initialize`, `ping` and `tools/list` itself and forwards only `tools/call`.
- `app/src/owner/client.ts` `UiToolsRequestEvent`; `ui_tools.reply` in `app/src/owner/methods.ts`.
- From 6a: the Tasks page (`ts-0181-ft`), the layouts (`ts-0187-hb`), the filter bar's chips and CEL (`ts-0190-tz`).
- S6's `src/agent/exec.ts`, `server/mcp.ts`, `src/agentDemo.ts`, `test/agent.test.ts`, `test/mcp.test.ts`, and its
  fixture repo (24 files) with a 12-task epic.

What this adds.
- The tool definitions in `app/src/ui/tools.ts`: name, description, input schema, and `readOnlyHint` for `query`.
  The Tasks page's surfaces only: `set_view`, `show_groups` and `highlight` take `field`; `open` takes `field`, `queue`
  and `experiments`. A call for Tracks or for runs is refused with the supported values listed, until Stage 9. The
  reducer keeps its Tracks code behind a list of built surfaces.
- The manifest, generated from the definitions into a committed JSON file that `build_shell` embeds in place of the
  empty one. A check fails when the file is stale.
- The window's answer: on `ui_tools.request` it reads the `tools/call`, maps it to an `AgentAction` with its source
  from `caller` (agent and model, or `external`), applies it to the live state, and answers with `ui_tools.reply`:
  an MCP result whose text Collide writes, and `isError` on a refusal. No MCP SDK.
- The reducer's Tasks view becomes the Tasks page's real state: `set_view`'s filter writes the filter bar's chips, and
  `group_by` and `sort` write the layout. `group_by` gains `category` (0.11).
- `query` over the tasks the window holds, with `filter` and `limit`, and no body. `fields`, the cursor and bodies
  are `ts-0207-en`'s.
- S6's 12-task epic as a TS fixture in `app/test/`, and its fixture repo and epic as a board in `fixtures/` (used by
  `ts-0205-qh` and `ts-0212-km`).

## Success criteria

- `tools/list` from the generated manifest names the five tools, and none launches, accepts, edits or deletes.
- Each tool's valid call applies; each refusal applies nothing: an unknown id, an id in two groups, a group with no
  reason, 13 groups, a bad sort key, an unknown surface or subject, and a call for Tracks or runs, with the
  supported values listed.
- Undo restores exactly the replaced state. A lens does not change when a task does.
- A `set_view` call shows in the filter bar as chips, and its CEL is the bar's.
- A `tools/call` through the shell (fake window replaced by the page under test) gets the reducer's answer.
- `pnpm test` and `cargo test --workspace` pass; the manifest check passes.

## Tests

Write these first.
- `app/test/`: the five definitions against `ToolManifest`'s schema; the stale-manifest check.
- The S6 ports: `agent.test.ts` "demo data", "agentSetView on the Tasks page" (the apply and Undo case), "lens" (the
  stamp and Undo case; the Tracks lens as a refusal), "highlight and open", "tools run against state", "tool input
  errors"; the three Tracks cases as refusals. `mcp.test.ts` "tools/list names the five generic tools" and "returns
  the page error for a bad call, and changes nothing".
- The window's handler over a fake owner: a `ui_tools.request` in, a `ui_tools.reply` out, for a valid call and a
  refusal; an `external` caller's source.
- `set_view` to chips and CEL, over the filter bar of `ts-0190-tz`.

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.11: The five tools; A view and a lens are two things; Chips. 0.9: an agent's tool inputs.
  - 0.2: the manifest. 0.15: typed reducer actions.
  - Stage 6b: The Tasks page's tools; Success Criteria (S6's 47 agent tests). Part L.
- Builds on `ts-0181-ft` (the Tasks page), `ts-0187-hb` (layouts) and `ts-0190-tz` (the filter bar), and names them.
- **Decision for the item, with a recommendation: the MCP layer.** Recommend no SDK: the shell already answers
  everything but `tools/call`, so the window writes a `CallToolResult` by hand. Alternative:
  `@modelcontextprotocol/sdk` 1.32.2 with zod 4.6.7, as S6 used; a new npm dependency, so an Owner's choice if
  picked. The plan says the window answers "each JSON-RPC message"; the split proposes text that matches 0.2.
- **Owner's choice, recommendation taken (2026-11-24): filters the chips have no group for.** 0.11's task filters
  include `status` and `ids`; the bar's groups are stage, category, source, labels and search. Recommend a chip for
  each ("Status: ...", "Only these N tasks") that writes its CEL term. Alternative: refuse them on the Tasks page.
- **Decision for the item, with a recommendation: the generator.** Recommend a script that writes the JSON from
  `tools.ts`, with a vitest check that compares them. Alternative: a hand-written JSON file and a check only.
- Area: `app/src/ui/`, `app/src/components/field/`, `app/src-tauri/src/lib.rs`, `app/test/`, `fixtures/`.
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

- Tools and manifest:
  - `app/src/ui/tools.ts` (new): `TOOLS` (query, set_view, show_groups, highlight, open), `TOOL_NAMES`,
    `manifestText()`. Name, description, `inputSchema` and `readOnlyHint` (query only). Only the Tasks page's surfaces
    are offered: set_view, show_groups and highlight take `field`; open takes `field`, `queue`, `experiments`.
  - `scripts/gen-ui-tools.ts` (new) and the root script `pnpm gen:ui-tools` write
    `app/src-tauri/ui-tools-manifest.json` from `tools.ts`. Node strips the types, so no new dependency.
  - `app/src-tauri/src/lib.rs`: `ui_tools_manifest()` reads the embedded file (`include_str!`) through
    `ToolManifest::from_json` and `check()`. `build_shell` and `collide-bridge` use it in place of the empty one.
- The window's answer:
  - `app/src/ui/call.ts` (new): `answerToolCall` reads a `tools/call`, maps it to an `AgentAction` with its source
    (`caller` is an ask: agent and model; `external`: external), applies it and writes the `CallToolResult` text.
    `isError` is true on a refusal. `query` runs over the tasks the window holds (`matches`, `corpusOf`).
  - `app/src/ui/serve.ts` (new): `replyTo` and `serveTools` take `ui_tools.request`, skip a request past its
    deadline, and answer with the rpc `ui_tools.reply`. `app/src/ui/useUiTools.ts` (new) is the React hook.
    `app/src/ui/store.ts` (new): `createUiStore`. `App.tsx` wires them in `Window`.
- The Tasks page's real state:
  - `app/src/ui/state.ts`: `FieldView.filter` is the bar's `Filters`; `GROUP_BYS` gains `category`; `Corpus` holds
    the vocabulary; `fieldScope` and `BUILT_*` lists. `actions.ts`: `user/field_scoped`. `validate.ts`: Tasks filter
    to `Filters`, vocabulary check, 1024 byte limit, Tracks and runs refused with the supported values listed.
    `reducer.ts`: scope, `describeFilter`, the query path.
  - `app/src/filters/model.ts` (`statuses`, `ids`, `celOf`, `filterCount`, `summaryOf`) and `FilterBar.tsx`
    (`SetChip`): "Status: ..." and "Only these N tasks" chips that write `status in [...]` and `key in [...]`.
  - `app/src/tasks/model.ts` (`sortedTasks`, `lanesOf` with a sort), `useTasks.ts` (reads filter, group_by and sort
    from the store), `TasksPage.tsx`.
- Fixtures: `fixtures/larder-board/` (24 files of S6's fixture repo, its epic `ep-001-lr` and 12 tasks, all
  `ready`) for ts-0205-qh and ts-0212-km. I scanned every copied file for local paths, user names and emails: none
  found, so nothing was replaced. Three source files and `package.json` are wrapped to 120 columns, same behaviour.
  `app/test/support/larder.ts` is the TS fixture of the 12 tasks (with labels). The fixture's own `node --test test/`
  fails on Node 24 (the directory is read as a module); S6's copy does the same, so it is not changed.
- Browser: `app/browser/bridge-tools.spec.ts`, with `World.uiToolsPort` and `World.mcp` in `support/world.ts`.
- Tests (names are the files):
  - `app/test/ui-tools-manifest.test.ts` (8), `ui-tools-agent.test.ts` (34, the S6 ports), `ui-tools-window.test.ts`
    (10), `ui-tools-chips.test.tsx` (6), `ui-tools-model.test.ts` (11), `ui-reducer.test.ts` (updated, 70),
    `support/cel-lite.ts` (the fake world reads `status in` and `key in`).
  - `app/src-tauri/tests/manifest.rs` (6) and the browser spec (1).
- Seen red at runtime, each against the old behaviour put back by a stub that I then removed:
  - Tracks counted as built: the Tracks refusals in `ui-reducer`, `ui-tools-agent` (6) and `ui-tools-window`, the
    "Tasks surfaces only" and the stale-manifest checks (10 tests).
  - No filter in `matches`, no sort in `sortedTasks` and no `status`/`key` CEL terms: the status and ids tests of
    `ui-tools-agent`, all four of `ui-tools-chips`, the CEL and sort tests of `ui-tools-model`, the query test of
    `ui-tools-window` (13 tests).
  - No scope reset, no deadline check: the three scope tests of `ui-tools-model` and two of `ui-tools-window` (5).
  - An empty manifest in `ui_tools_manifest()`: four of the Rust `manifest` tests and the browser spec.
  - Not seen red: the refusals that the old reducer already made (unknown id, id in two groups, no reason, 13
    groups, bad sort key), undo, lens, and the `tools/list` names from the file, because they pass on old code.

### Decisions for the owner

- **A Tasks filter names only known values.** An unknown epic, status, label or source is refused and the known ones
  are listed (at most 20). Alternative: accept it and show no tasks. Recommend refusing: the agent learns the name.
- **The expression is at most 1024 bytes.** The daemon reads no more, so a longer filter is refused with the size.
  Alternative: cut it. Recommend refusing: the agent can narrow the filter.
- **The Tasks page's state restarts when the board or view changes** (`fieldScope`, ending Undo). Alternative: carry the
  filter over. Recommend restarting: a filter of one view must not narrow another.
- **`group_by` epic, label and source are stored but not drawn.** The Tasks page lays out status and category only.
  Alternative: draw them now. Recommend a later item with the layout work.
- **`query` rows**: `{id, title, epic, status, labels, source, depends_on}`, 100 rows by default, 500 at most, with
  `total`, `returned` and `more`. No body, no `fields`, no cursor (ts-0207-en).
- **An unknown ask id** gets agent = the id and model `unknown`, so the source is still written. Alternative: refuse.
  Recommend keeping it: the shell already vouched for the caller.
- **The embedded manifest is a new file**; `fixtures/ui-tools/manifest.json` stays as the Rust tests' own fixture.
- **The browser spec uses the Tasks page's existing repository** (`support/octo-board.ts`), not `larder-board`: it needs
  a real daemon but no new fixture. Recommend `larder-board` for ts-0205-qh.
- Review (2026-11-28): the recommendations above are taken, except one. A `group_by` the Tasks page does not draw (epic,
  label, source) was stored and answered "Done" while the screen did not change, and no item draws them. It is now
  refused like Tracks, with "not drawn on the Tasks page yet; supported: status, category" (`BUILT_GROUP_BYS` in
  `state.ts`), and the manifest offers those two only. Tests: the epic refusal and the manifest's enum. Whether the
  Tasks page should draw epic, label and source lanes (0.11 lists them) is a plan question for the owner. One fix to the
  text: the ask box is `ts-0203-xn`, not `ts-0210-mz`.

### Not done, by design

- `query` with `fields`, the cursor and bodies: ts-0207-en.
- Tracks and runs on any tool (Stage 9). Drawing `group_by` epic, label and source (refused until then; see the review).
- The in-app ask box that calls these tools: ts-0203-xn. `larder-board` is read by ts-0205-qh and ts-0212-km.
