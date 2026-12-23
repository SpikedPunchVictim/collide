---
id: ts-0203-xn
kind: task
status: done
title: "App: the ask box and the chip on the Tasks page"
owners: []
links:
  - { type: blocked-by, to: ts-0202-ab }
---

## Goal

The owner can ask from the top bar and see the change on the Tasks page: the ask box shows one line per call, the chip
says what changed, Undo takes it back, and a failure says why. This is the first time an ask draws on the screen,
over fake streams and through the bridge with fake Claude.

What exists.
- The top bar (`ts-0179-ke`), the Tasks page (`ts-0181-ft`), the filter bar and Save as a view (`ts-0190-tz`), the
  layouts (`ts-0187-hb`), the CSP and markdown (`ts-0183-ee`).
- `ask.start` and `ask.cancel` in `app/src/owner/methods.ts`; the daemon's ask path and the shell's notices
  (`ts-0201-us`); the tools and the reducer on the Tasks page (`ts-0202-ab`).
- `app/src/components/LensBanner.tsx` (`ts-0042-vn`).
- The mock: `askBtnHtml`, `askPopHtml`, `bigAsk`, `applyAsk`, `achipHtml`, `cancelAsk`, `endAsk`, `undoAsk`;
  notes 47, 49, 50, 52 and 53.

What this adds.
- The Ask button in the top bar and its box (note 47): examples, the request, one line per call written by Collide
  (`query tasks: 12 rows`, `show_groups: 4 groups, 11 tasks`), and Cancel. The ask goes on when the box is closed.
  Each ask starts fresh; the box is not a chat.
- The chip (note 49): on the surface the ask changed, above what it changed. Collide's statement first (the
  expression and count, or the groups and tasks), then the agent's title and words marked unverified, the source
  (agent and model, or "external client") and the time. Undo takes back the last change only, and a person's own
  change ends it.
- The box closes when the ask succeeds. A failure keeps it open with the plain text of 0.11 and the agent's closing
  words; a red dot shows on the button if the box was closed (note 52).
- Save as View on a `set_view` chip: the chips' CEL, `layout.groupBy` and `layout.sort`, saved through
  `task.save_view` as a personal view, under a name the person gives.
- `highlight` draws a ring and a chip on the marked tasks (note 53). A `show_groups` change shows its chip here; the
  lens's board is `ts-0204-ea`'s.
- The flag (note 50): a `show_groups` ask with no read shows "No files were read in this ask" in amber. A Read, Grep
  or Glob (Claude) or a `read` or `search` tool call (ACP) clears it. For an external client the chip says its
  reads are not visible.

## Success criteria

- Over a fake owner: the lines, the chip, Undo, and a person's change ending Undo each behave as above.
- The box closes on success; each failure text of 0.11 that this item can reach shows with the box open; the red
  dot shows when the box was closed.
- The flag shows for a `show_groups` ask with no read, and not after a Read, a Grep, a Glob, an ACP `read` or an
  ACP `search`; an external change says its reads are not visible.
- Save as View writes a personal view whose `where`, `layout.groupBy` and `layout.sort` reopen the same Tasks page.
- In a browser, through the bridge and a real daemon on a temp root, one ask over fake Claude draws a chip on the
  Tasks page, and Undo removes it.
- `pnpm test` passes.

## Tests

Write these first.
- `app/test/`: the box, the lines, the chip, Undo, the failure texts, the red dot, the flag cases, Save as View.
- `app/browser/`: one ask over fake Claude through the bridge; the chip; Undo.
- The S6 ports: `agent.test.ts` "ask state" (two tests) and "Save as view keeps the view the change made";
  `agent-ui.test.tsx` "agent chips" (a Tasks sort in place of S6's Tracks sort, and Save as view asks for a name);
  `mcp.test.ts` "launches the configured agent, relays its tool calls and the end, and the change is credited to
  it" (the browser test) and "reports an agent that read but changed nothing, and a failure".

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.11: The ask box; Chips; the flag ("A lens made from task text alone"). Revision 26: the chip sits on the
    surface the ask changed, and the box closes on success (note 49, decided).
  - Stage 6b: The ask box; Success Criteria (the flag). Part L.
- Builds on `ts-0179-ke` (the top bar), `ts-0181-ft`, `ts-0187-hb` and `ts-0190-tz`, and names them.
- **Owner's choice, recommendation taken (2026-11-24): the agent's closing words.** Recommend the text of the last
  assistant message in the stream, cut at 600 characters, as plain text with control characters stripped (0.9).
  Alternative: every assistant message; longer, and the chip is not a chat.
- **Owner's choice, recommendation taken (2026-11-24): which agent the box uses.** Recommend `ask.agent` from Settings,
  named in the box, with no picker here, as the mock draws it; the Agents page's "The Ask box uses" (`pickAskAgent`,
  `ts-0210-mz`) sets it. Alternative: a picker in the box too; a second place to choose.
- Area: `app/src/components/` (a new `ask/` folder, the top bar, the Tasks page), `app/src/ui/`, `app/test/`,
  `app/browser/`.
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

The wire (the owner's extra Rust change): `ask.start` carries the window's board id.
- `core/src/ask.rs`: `AskStartParams` and `AskStartDaemonParams` gain a required `board` (`NonEmpty`). `pnpm gen` was
  run for `schemas/` and `packages/pack-sdk/src/generated/`.
- `host/src/daemon.rs` `ask_start`: `<board root>` is the root of the board the ask names (`board_root`). An unknown
  board is refused before launch as an owner error (NOT_FOUND). `last_opened_board` is gone.
  `host/src/ask_runner.rs` `AskPlan.board_root` is a `PathBuf`.
- Rust tests: `core/tests/ask_protocol.rs` `a_start_without_a_board_is_refused_in_both_shapes`;
  `host/tests/adapters/claude/ask_run.rs`
  `board_root_in_the_entry_is_the_root_of_the_board_the_ask_names_not_the_one_opened_last` and
  `an_ask_for_a_board_the_daemon_does_not_know_is_refused_before_launch`; `app/src-tauri/tests/rpc.rs`
  `an_ask_start_with_no_board_is_refused_and_registers_nothing`; `app/src-tauri/tests/ask.rs`
  `a_board_the_daemon_does_not_know_is_refused_through_the_shell_and_its_token_ends`. Red at runtime: the two
  `ask_run.rs` tests (seen failing before the daemon change). The others are compile errors before the field existed.

The app (`app/src/ask/`, new):
- `model.ts`: `askReducer`, `initialAsk`, `runOfChip`, `failureWords`. State of the box and of each ask: lines, reads,
  chips it left, closing words (last assistant message, chunks joined until a tool call, cut at 600, cleaned), cost,
  phase. Success closes the box. A failure keeps it open, or sets `unread` (the red dot) when it is shut.
- `controller.ts`: `createAsk`. Reads `ask.agent` and `agents.<id>` with `config.get`, sends `ask.start` with the board,
  writes one line per call the window answered (Collide's words, from the reply and the chip), follows `ask.event` and
  `ask.outcome`, cancels on `pagehide`. Guards: empty request, busy, no board, unreadable settings.
- `chip.ts`: `shownChip`, `chipWord`, `flagOf`, `FLAG_WORDS`, `readsWords`, `byWords`, `timeWords`, `savedViewOf`
  (the chip's CEL, `layout.groupBy` and `layout.sort`, from the view the change made).
- `AskBox.tsx`, `AskButton.tsx`, `AskChip.tsx`, `AskChipSlot.tsx`, `useAsk.ts`: the mock's words and layout. The
  agent's words are text in every place (title, reason, closing words, a failure's text).
- `app/src/ui/serve.ts`: `ToolsView.answered` and `AnsweredCall`. `ui/state.ts`: `Chip.view`. `ui/reducer.ts`:
  `applySetView` records the view the change made.
- `App.tsx` (hook-up), `frame/Frame.tsx` (`ask` prop, before Settings), `field/TasksPage.tsx` (`sortOfField`: the
  agent's sort, else the selected view's `layout.sort`, so a saved view reopens the same Tasks page; `MarkedContext`),
  `field/marked.ts`, `field/CardButton.tsx` (ring and `data-marked`), `field/useTasks.ts` (`marked`).

Tests, by name of file (all written first):
- `app/test/ask-model.test.ts` (30): lines, reads, closing words, failure texts, red dot, cost words. Red at runtime
  against a stub reducer (27 failed).
- `app/test/ask-controller.test.ts` (29): start, lines, Cancel, window closing, lookup (who made a chip), Undo ended by
  a person's change. Red at runtime against a no-op controller (24 failed). Ports S6 "ask state" and the unit half of
  `mcp.test.ts` "launches the configured agent" and "reports an agent that read but changed nothing, and a failure".
- `app/test/ask-chip.test.ts` (20): the flag cases (no read; Read, Grep, Glob, ACP read and search clear it; external
  client says not visible), Save as View incl. S6 "keeps the view the change made, even after later edits", and the
  reopen (`sortOfField`). Red at runtime with `flagOf` and `savedViewOf` stubbed (10 failed).
- `app/test/ask-ui.test.tsx` (18): box, lines, failure texts, red dot, chip, Undo ended, Save as a view, markup in the
  agent's words not drawn. Ports S6 "agent chips". Its first run was against missing modules, so it was not seen red
  against a stub.
- `app/browser/bridge-ask.spec.ts` (3, over the real daemon and fake Claude): the configured agent launches, its calls
  are relayed, the change is credited to it and Undo takes it back; an agent that read but changed nothing; an agent
  that failed. Red at runtime with the Ask button left out of `App.tsx` (3 failed).
- `app/browser/fake-ask.spec.ts` (14, over a fake owner, world `field-ask` in `app/test/support/ask-world.ts`): box,
  examples, lines, Cancel, red dot, no-change text, chip and Undo, Undo ended, Save as a view, ring, the flag cases.
  Red at runtime with the Ask button left out (13 of 14 failed; the external-client test needs no button).
- `app/test/owner-types.test.ts`: `ask.start` params include `board`.

### Decisions for the owner

1. Folder: `app/src/ask/` in place of `app/src/components/ask/`; the app has no `components/` folder of its own
   (`components/ui/` is the shared kit). Alternative: move it. Recommend: keep.
2. Who writes the lines: the window, from the calls it answers (`ToolsView.answered`), so "N tool calls" counts the
   calls of Collide's tools only, not the agent's own Read or Bash. Alternative: count the stream's `tool_call` events.
   Recommend: keep; the stream's reads are counted separately for the flag.
3. The chip finds its ask by the chip ids the ask made (`runOfChip`); `ActionSource` is unchanged. Alternative: put the
   ask id in the source. Recommend: keep, it needs no wire or reducer change.
4. `Chip.view` carries the view the change made, so Save as View ignores later edits. Alternative: read the live view.
   Recommend: keep (S6's test says so).
5. Closing words join message chunks until a tool call. Two assistant messages in a row with no call between them are
   one text. Alternative: split on every `turn` boundary the stream gives. Recommend: keep until the stream says more.
6. The red dot clears when the box is opened. The mock clears it at the next ask. Recommend: clear on open.
7. A window that closes or reloads writes "cancelled: the window was closed or reloaded" and sends `ask.cancel`. The
   box does not survive a reload. Alternative: keep asks across a reload (needs a store). Recommend: keep.
8. The chip shows for `set_view`, `show_groups` and `highlight`, not `open`. Alternative: a chip for `open`. Recommend:
   keep; `open` changes no view, and its Undo is the tab.
9. The ring is drawn through a context (`MarkedContext`) read by `CardButton`, not a prop of every column. Alternative:
   prop-drill. Recommend: keep.
10. `board` is required on `ask.start`, not optional with a fallback. Alternative: fall back to the board opened last.
    Recommend: required; the fallback was the bug.
11. A bare `<board root>` in the entry loses its trailing slash. Recommend: keep.
12. Plan text to propose for 0.11, "The ask box": "`ask.start` carries the board the window shows; the daemon refuses
    an unknown board before launch." Not edited in IMPLEMENTATION_PLAN.md.
- Review (2026-11-28): the recommendations above are taken. `ask.start` now names the window's board, so the
  `last_opened_board` carry from `ts-0201-us` is closed. Decision 12's sentence for 0.11 goes in the next plan
  revision, with `ts-0201-us`'s connection rule.

### Not done, by design

- The Agents button in the box and the confinement flag: the Agents page is `ts-0210-mz`.
- The lens board (groups as lanes, "Keep", "Clear the marks", "Close the lens"): `ts-0204-ea`. A `show_groups` chip
  shows here with its flag, and nothing more.
- `open` has no chip (decision 8). Tracks and Queue sorts: later items of Stage 6b.
