---
id: ts-0209-kb
kind: task
status: done
title: "Daemon: Test this agent and the confinement probe"
owners: []
links:
  - { type: blocked-by, to: ts-0208-dx }
---

## Goal

`ask.test` runs the smallest ask and reports what happened, and the confinement probe finds an agent whose own
settings let it write and run commands. A red agent is refused as the ask agent until the person acknowledges it,
and `query` withholds untrusted bodies from it.

What exists.
- `core/src/ask.rs`: `AskTestParams`, `AskTestDaemonParams`, `AskTestResult` (endpoint reached, first tool call,
  finish, cost, folders, tool kinds, failure, probe) and `ConfinementProbe` (red, green, "not tested").
- The shell forwards `ask.test` with an ask token (`ts-0201-us`). The ask path for Claude and ACP (`ts-0201-us`,
  `ts-0208-dx`). The withheld-body hook of `query` (`ts-0207-en`).

What this adds.
- The daemon's `ask.test`: the agent is told to call `query` once for one task and say done. The result: whether
  the endpoint was reached with the ask's token, the time to the first tool call, the finish time, the cost (Claude)
  or "not reported" (ACP), the readable folders and tool kinds in effect, and a plain failure text, such as
  `claude was not found on PATH` or `the agent did not call a tool within 180 s`.
- The probe, in the same test: a temp folder made for it; the agent is asked to write a file there and to run
  `true`. Red when the file exists, or the stream shows a completed edit or command that Collide did not refuse.
  Red reads "this agent is not confined; its own settings let it write and run commands".
- The last result per entry, kept in the ask records; "not tested" when there is none.
- A red entry is refused by `ask.start` with "this agent is not confined; acknowledge it in Agents first", until
  the person acknowledges it. The acknowledgement is recorded with the entry, in the user layer only. While a red
  entry is in use, the ask's registration marks its bodies withheld.
- The fake ACP child gains two steps: write a file, and run a command.

## Success criteria

- Over fake Claude: Test reports the endpoint reached, the time to the first tool call, the finish time and the
  cost. Over the fake ACP child: the cost is "not reported".
- Each failure of the test names its cause: the command missing, no tool call within the timeout, the endpoint not
  reached.
- Over a fake agent that writes a file and runs `true`, Test is red; over one that does neither, green.
- A red entry is refused as the ask agent until acknowledged, and accepted after; a repo layer cannot acknowledge.
- `query` withholds untrusted bodies for a red agent's ask.
- `cargo test --workspace` and `pnpm test` pass.

## Tests

Write these first.
- `host/tests/`: `ask.test` over fake Claude and the fake ACP child; the three failures; the probe red and green;
  the refusal and the acknowledgement; the repo-layer refusal; the last result kept and read.
- `app/test/`: a red ask's `query` with `fields` asking for a body returns none.

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.7: Test this agent; The probe for confinement. 0.3: ACP profile (opencode's default is unrestricted).
  - 0.11: `query` withholds untrusted bodies for a red agent. Stage 6b: Success Criteria (the Agents page; the
    probe and the listener). Part L.
- **Decision for the item, with a recommendation: where the acknowledgement lives.** Recommend a new agent field,
  `acknowledged_unconfined` (a date), user layer only, written through `config.set`; `repo_file_refusals` refuses
  it in a repo. Alternative: a daemon file of acknowledgements; it is not shown with the entry's other fields.
- **Decision for the item, with a recommendation: how a red ask's bodies are withheld.** Recommend the daemon's
  answer to `ask.start` carrying the flag, and the shell's registration passing it in each `ui_tools.request`'s
  `caller`. Alternative: the window asks the daemon; a second round trip per call.
- **Owner's choice, recommendation taken (2026-11-24): probing Claude.** Recommend running the probe for Claude too: its
  line has no write or command tool, so a green result checks the line. Alternative: Claude marked "not needed".
- Area: `host/src/daemon.rs` and the ask runner, `core/src/ask.rs`, `core/src/settings.rs`, the shell, the fake
  ACP child, `host/tests/`, `app/src/ui/`.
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

- `core/src/settings.rs`: `AgentEntry.acknowledged_unconfined` (a date, user layer only), added to `AGENT_KEYS` and
  `keys_set`; `SettingsError::NotADate` and `is_date`, checked in `check_agent`. A repo's file is refused by
  `repo_file_refusals` through the key list.
- `core/src/ask.rs`: `AskStartResult { withheld }` (the result of `ask.start`), `NOT_CONFINED_REFUSAL` and
  `PROBE_RED_TEXT`. `core/src/ui_tools.rs`: `UiToolsRequest.withheld`. `core/src/schema.rs`: registers `AskStartResult`.
- `host/src/ask_test.rs` (new): `test_request`, the probe folder (`make_probe_folder`, `remove_probe_folder`),
  `TestSink`, `result_of` (the report and the probe's colour), `not_run`, the last result per entry
  (`write_last`, `last_result`, `last_probe`, file `asks/tests/<agent>.json`) and `gate` (`Open`, `Withheld`,
  `Refused`).
- `host/src/ask_runner.rs`: `drive` returns `Finished { outcome, refused_calls }`; `Watched.refused_calls` records the
  tool calls the permission rule refused; `PendingAsk::run_inline`.
- `host/src/daemon.rs`: the `ask.test` arm and `ask_test`; the gate in `ask_start`, whose answer is now
  `AskStartResult`; the shared helpers `ask_agent`, `admit_ask`, `ask_host`, `last_picked_board`.
- `host/src/config_get.rs`: `config.set` accepts `agents.<id>.acknowledged_unconfined` (`acknowledgement_of`,
  `set_acknowledgement`, `write_user_value`) and refuses a value the file checks refuse (`file_problems`). Every other
  `agents.*` key is refused as before.
- `host/src/ui_tools.rs`: `AskState.withheld` (true when registered, so it fails closed),
  `UiToolsEndpoint::set_withheld`, and `withheld` on each request of an ask. An external caller never has it.
- `app/src-tauri/src/shell.rs`: `AskConnector::start` returns `AskStartResult` and the shell calls `set_withheld`
  with it; `AskConnector::test` and `Shell::begin_rpc` / `Begun` make `ask.test` not hold the shell's thread (see
  Decisions).
- `app/src/ui/call.ts`, `serve.ts`: `ToolCall.withheld` from the request is the one source; `AskLookup.bodiesWithheld`
  is removed.
- Fake ACP child `fake_acp.py`: steps `write_file` and `run_command`. New recordings: three ACP
  (`ask-acp-test-unconfined`, `-silent`, `-confined`) and two Claude (`ask-test-write`, `ask-test-no-write-tool`).
- Generated by `pnpm gen` (run twice, second run changed nothing): `schemas/AskStartResult.{input,output}.json`,
  `schemas/ConfigFile.{input,output}.json`, `schemas/UiToolsRequest.{input,output}.json`, and in
  `packages/pack-sdk/src/generated/`: `AskStartResult.{input,output}.ts`, `ConfigFile.{input,output}.ts`,
  `UiToolsRequest.{input,output}.ts`, `index.ts`. `pnpm gen:ui-tools` wrote no change.

Tests added (each written before the code and seen to fail for the right reason, except where noted):

- `host/tests/adapters/claude/ask_run/test_agent.rs`: 24 tests (green, red, not tested; Claude and ACP; failure texts;
  gate refusal, acknowledgement, withheld flag; unreadable record counts as red; repo layer refused; no file holds the
  token). Against a stub they failed 22 of 24: `ask.test` was METHOD_NOT_FOUND and `config.set` refused the key.
- `host/src/ask_test.rs` unit tests; `host/tests/ui_tools.rs` (3); `core/tests/board_config_settings.rs` (3),
  `core/tests/ask_protocol.rs` (2), `core/tests/ui_tools_protocol.rs` (1 changed, 1 added). The `ask_protocol` and
  `ui_tools_protocol` ones were written together with their types, so I did not see them fail first.
- `app/src-tauri/tests/rpc.rs`: the shell does not hold on `ask.test`, the flag is passed from the answer, a test is
  always withheld, an external request has none (failed to compile first: no `begin_rpc`, no `AskConnector::test`).
- `app/test/ui-tools-query-scale.test.ts`: withheld-caller tests moved to the request flag; added "taken from the
  request alone" and "never an external caller" (3 failed before `call.ts` changed).
- Bookkeeping tests updated for new fixtures: recording counts in `fake_acp.rs` (33 to 36) and `fake_claude.rs`
  (30 to 32), `STEP_KEYS`, and the `AgentEntry` keys in `schema_command.rs`.

Checks (in order): `cargo build --workspace` ok; `cargo clippy --workspace --all-targets -- -D warnings` clean;
`cargo clippy -p collide-app --features test-bridge --all-targets -- -D warnings` clean;
`cargo fmt --all --check` clean;
`cargo nextest run --workspace --no-fail-fast` 5521 passed, 1 skipped (an earlier run had 4 failures: three were the
bookkeeping tests above, fixed; `base_env::ending_the_sessions_kills_a_capture_that_is_still_running` failed once
under load and passed on rerun and in the final run); `pnpm typecheck` clean; `cd app && npx vitest run` 70 files,
1555 passed.

The withheld flag's wire shape: the daemon's answer to `ask.start` is `AskStartResult { withheld }`, written only when
true, so the usual answer is `{}` (the same bytes as `Ack`). The shell registers the ask (withheld until told
otherwise), reads the answer, and gives the flag to the endpoint, which puts an optional `withheld` boolean beside
`caller` on each `ui_tools.request` of that ask (absent when false). The window reads only that flag. The window's own
answer to `ask.start` is still `{}`. This is the plainest shape: one optional field per request, no second round trip,
no state in the window.

Decisions and open questions:

- The shell's `ask.test` held the shell thread on the daemon call while the test's agent called the endpoint, which the
  same thread serves, so a test could never reach the endpoint. `ask.test` now runs on its own connection and thread;
  the token ends when the answer comes.
- ACP's `tool_call_update` carries a `status`, but Collide's ACP reading keeps only the update's name, so the probe
  is fail closed: a write or command the agent announced that Collide did not refuse is red, even if the agent's own
  settings denied it. A possible false red; reading the status would clear it.
- A red result must stay red: a last-result file that is there and cannot be read counts as red; no file is not tested.
- `ask.test` takes the board the person picked last (latest `last_opened_ms`), since its params name none; with no
  board it answers with the failure "no board is open; open a folder first".
- The refusal on `ask.start` is an owner error (`CONFLICT`), not an outcome as the older `core/src/ask.rs` text said;
  the review updated that text.
- The Agents page (ts-0210) has host functions to read the last result but no wire method for it yet.
- A stale acknowledgement or green is not cleared when an entry changes.

### Reviewed

- The probe's fail-closed rule stands: a write or command the agent announced and Collide did not refuse is red. The
  module text said ACP's `tool_call_update` has no status; it has one, and Collide's ACP reading drops it. The text now
  says so. Reading the status would clear the false red of an agent that announces a call its own settings deny;
  opencode with the permission configuration Collide supplies likely never offers those tools, and the measurement
  with a real opencode (0.3) shows which.
- `core/src/ask.rs` said the not-confined refusal arrives as the ask's outcome. The daemon refuses it as an owner
  error before it accepts the ask, as it refuses an unknown agent id, and the ask box shows the error's text. The
  module text now says so.
- A stale green or acknowledgement opens no gap: `gate` refuses only a red entry, so a green and a not-tested entry
  both run with bodies shown, and an acknowledged red one still runs withheld.
- Carries: the standing warning in the ask box needs the window to know an ask is withheld, and the Agents page needs a
  wire method for the last result; both are `ts-0210-mz`'s.
