---
id: ts-0208-dx
kind: task
status: done
title: "ACP: the ask profile, paths after realpath, the listener"
owners: []
links:
  - { type: blocked-by, to: ts-0207-en }
---

## Goal

An ACP agent can be the ask agent: the ACP engine of Stage 3 with an ask profile in `host`, and no new trait. Collide
allows a read or a search only inside the readable folders, after `realpath`, refuses everything else, and checks
that the agent opened no network listener it should not.

What exists.
- The ACP engine (`host/src/adapters/acp/`): `AcpSession` (no `fs`, `terminal` or `elicitation` capability; picks
  `allow_once`, never an "always" option; `Cancel`), `AcpOptions` with `McpServer::Http` (empty by default,
  `ts-0087-mf`), `AcpProfile` with no real profile (`ts-0088-pk`, `ts-0090-jd`), the model through `configOptions`
  or `session/set_model`, and `AcpAdapter::feed` with `start_on_launch` (`ts-0092-tw`).
- `host/src/acp_probe.rs` `probe_through_shim` (the `initialize` probe, no caller yet).
- `core/src/agent.rs` `PermissionRequest`: kind and input, but no paths (`ts-0089-wv`).
- The fake ACP child (`host/tests/adapters/acp/fixtures/fake_acp.py`) and its recordings.
- ACP entries in settings (`command`, `args`, `env`), and a budget on one as a load error (`ts-0105-jv`).
- The daemon's ask path for Claude (`ts-0201-us`). The results of `ts-0198-tf`.

What this adds.
- The ask profile for an ACP entry: the child's environment is `PATH`, `HOME`, the entry's `env` lines and its
  secrets; the working directory is the first readable folder; `session/new` carries the endpoint as an HTTP MCP
  server with the ask token in an `Authorization` header; the model from the entry; Collide's timeout only.
- `initialize` is the probe for `mcp_servers: http`: no HTTP support gives "this agent cannot use HTTP MCP servers"
  before `session/new`.
- The permission rule: `read` and `search` get `allow_once` when every reported path, after `realpath`, is inside a
  readable folder, also after `realpath`. A request with no path is refused, and so is every other kind. With no
  `allow_once` option the answer is `Cancel`.
- `PermissionRequest` gains the paths from ACP's `toolCall.locations`.
- The profile refuses `--mdns`, a `--hostname` that is not loopback, and `--cors` in `args`, with a message that
  names the flag.
- The listener check: after start, `lsof` by the child's pid for listening TCP ports, behind a seam. A port found is
  kept in the ask's record for the Agents page.
- A permission configuration for opencode, supplied by the profile, only if `ts-0198-tf` found that one confines it.
- The daemon picks the adapter by the entry's kind for an ask. The fake ACP child gains the endpoint call step of
  `ts-0201-us`'s fake Claude, with the URL and header from `session/new`.

## Success criteria

- Over the fake ACP child: a read inside the readable folders is allowed; a read outside them, a read with no path,
  an edit and a command are each refused; a symlink inside a readable folder that points out of it is refused after
  `realpath`; `Cancel` when no `allow_once` exists.
- An agent with no HTTP MCP support is refused with the plain text. A timeout stops the child and says so. Cancel
  ends the ask.
- `session/new` holds the endpoint and the ask token; the token is in no argv, log or record.
- `--mdns`, `--hostname 0.0.0.0` and `--cors` are each refused, naming the flag.
- The listener check reports a port the child opened, and none when it opened none.
- The child's environment holds `PATH`, `HOME`, the `env` lines and the secrets, and nothing else.
- An ACP `read` or `search` tool call clears the "no files were read" flag end to end.
- `cargo test --workspace` passes.

## Tests

Write these first.
- `host/tests/adapters/acp/`: each permission case over the fake ACP child, with a temp folder holding a symlink
  that points outside; the HTTP refusal; the three flag refusals; `session/new`'s server entry; the environment.
- `host/tests/`: the daemon's ACP ask over the fake child: timeout, Cancel, the endpoint call reaching a fake
  window, the flag cleared.
- The listener seam with a fake `lsof`, and one real `lsof` against a listener the test opens on 127.0.0.1.
- The S6 port: `agents-server.test.ts` "an ACP agent starts with PATH, HOME and what the settings add".

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.3: ACP profile; An ACP agent's listener; Budget and timeout; The ask role requires `mcp_servers: http`.
  - 0.7: agent entries. Stage 6b: The ask box ("the ACP engine's ask profile for opencode"); Success Criteria (the
    launch specs; the probe and the listener). Part L.
- Out of scope: ACP agents in file runs. `ts-0092-tw` and `ts-0140-gk` left that choice to this stage; the plan
  defers a real ACP agent for runs (Deferred), and this item does not wire it.
- **Decision for the item, with a recommendation: where paths come from.** Recommend `toolCall.locations[].path`
  only, as a new `paths` field on `PermissionRequest`; a request with no locations has no path and is refused.
  Alternative: also read paths out of `rawInput`; its shape is the agent's own. `ts-0089-wv` said the ask box did
  not need paths; the realpath rule does.
- **Decision for the item, with a recommendation: the listener check.** Recommend `/usr/sbin/lsof -a -p <pid>
  -iTCP -sTCP:LISTEN -nP`, run once a few seconds after start and again at the end. Alternative: on each event; it
  runs a process per event.
- Area: `host/src/adapters/acp/`, `core/src/agent.rs`, `host/src/daemon.rs` and the ask runner, the fake ACP child,
  `host/tests/`.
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

Status left `ready`; nothing committed.

**What changed, by file and symbol**

- `core/src/agent.rs`: `PermissionRequest.paths: Vec<String>` (serde default, skipped when empty). Paths come only from
  `toolCall.locations[].path`; every construction site gained `paths: Vec::new()` (Claude's `session.rs`, `run_cli.rs`,
  `core/src/testing/*`, and the tests that build one). Generated: `pnpm gen` ran twice, the second changed nothing. The
  24 files that changed:
  `schemas/{AgentEvent,AskNotice,OwnerNotice,PermissionRequest,QueueListResult,RunOutputResult}.{input,output}.json` and
  `packages/pack-sdk/src/generated/` with the same six names, `.input.ts` and `.output.ts`.
- `host/src/adapters/acp/session.rs`: `location_paths` and `hold_request` fill `paths`. The `read_response` handshake
  step checks `AcpOptions::require_http_mcp` and, unless `probe::probe` says `mcp_http: Yes`, writes no `session/new`
  and reports `mcp_http_no` or `mcp_http_unknown` (the handshake is then failed).
- `host/src/adapters/acp/options.rs`: `AcpOptions.require_http_mcp`, `requiring_http_mcp()`.
- `host/src/adapters/acp/ask.rs` (new): `AcpAskProfile`, `AcpAskLaunch`, `acp_ask_launch`, `AskPermissions::decide`,
  `Decision`, `OPENCODE_CONFIG`, `OPENCODE_CONFIG_VAR`. No new trait; `mod.rs` gained the `acp: ask` row.
- `host/src/listeners.rs` (new): `Listener`, `ListenerSource`, `ListenerCheck` (`system()`: real `lsof`, first look 3 s
  after start), `lsof_listeners`, `parse_lsof`, `ListenerLog`, `When`.
- `host/src/ask_runner.rs`: `start` picks the adapter by `entry.kind` (`start_claude`, `start_acp`);
  `AskHost.listeners`; `Launched.acp: Option<AcpWatch>`; `watch` writes the session's own writes, answers each
  permission request through `AskPermissions`, runs the listener checks, closes stdin after the turn, stops a child
  whose handshake is dead (`Stopping::Dead`); `record_of` gained `listeners`.
- `host/src/daemon.rs`: `DaemonOptions.listener_check` (default `ListenerCheck::system()`), `Shared.listener_check`,
  passed to `AskHost`.
- Tests and fixtures: the fake ACP child `host/tests/adapters/acp/fixtures/fake_acp.py` gained `write_message`,
  `dump_launch`, `write_pid`, `listen` and `tools_call` (the endpoint-call step, URL and header taken from
  `session/new`); eight `ask-acp-*` recordings; `host/tests/adapters/acp/fake.rs` (`play_with`), `fake_acp.rs` (step
  keys, recording count).

**Rules as built**

- Launch: environment is `PATH` and `HOME` from the base, the entry's `env`, the secrets (through the shim, in no file)
  and Collide's run markers (`COLLIDE_RUN`, `COLLIDE_RUN_START`). The working folder is the first readable folder. The
  command is looked up on the base `PATH` (an absolute path must be an executable file). `--mdns`, a non-loopback
  `--hostname` and `--cors` are refused with the flag named (settings load refuses them too). Model is the entry's; only
  Collide's timeout applies.
- `session/new` carries the endpoint as an HTTP MCP server named `collide`, `Authorization: Bearer <token>` in its
  headers. The token is in no argv, no environment variable, no log, no event and no record; it is in the phase's own
  journal, which holds every write to the child (the same journal that holds Claude's request). A test shows this.
- Permission: `read` and `search` get `allow_once` only when every `paths` entry, after `realpath`, is inside a readable
  folder after `realpath`; the paths and roots are resolved when the request comes. Everything else is refused: other
  kinds, no path, a relative or unresolvable path, a path outside. With no `allow_once` option the answer is `Cancel`
  (no `PermissionUnanswerable`). The `allow_always` option is never chosen.
- Listener check: `lsof` is run through a seam; once `first_after` after the start (or earlier if the turn ends first)
  and once at the end, before stdin is closed or before a stop. If the agent had already ended, the check records "the
  agent had ended before this check" and does not look. A failed check is a `problem` in the record, never a refusal.
- Listener record shape, `listeners` in `asks/<ask>/record.json` (`null` for a Claude ask):
  `{"checks":[{"when":"after_start"|"at_end","found":[{"address","port"}],"problem":null|text}],"found":[union,
  sorted]}`. `address` is `*` for every address. No schema or wire type carries it.

**opencode**

- `OPENCODE_CONFIG_CONTENT` is set only when the entry's `command` basename is exactly `opencode`, to
  `{"permission":{"edit":"deny","bash":"deny","webfetch":"deny","task":"deny"}}`. No file is written anywhere (not in a
  readable folder, not in a repository).
- Environment test, as asked: for opencode, `PATH`, `HOME`, the `env` lines, the secrets, plus `OPENCODE_CONFIG_CONTENT`
  (and the run markers every ask carries); for any other ACP entry, nothing else. The daemon-level tests compare the
  child's own dump with an oracle environment, which absorbs what `sh` and the macOS python shim add by themselves.
- An entry whose `env` or `secrets` name `OPENCODE_CONFIG_CONTENT`, for an opencode command, is REFUSED at the ask with
  a message that names the variable. Reason: replacing Collide's value would silently drop the confinement; ignoring the
  entry's would hide that the person's setting is not used. For any other agent the variable passes through as any `env`
  line does.
- Not verified: `task` as an opencode permission key (named in the brief, unverified). Nothing here is measured against
  a real opencode; no real opencode or model was run. The Test-this-agent probe (ts-0209-kb) is what shows whether it
  confines.
- opencode listens on `127.0.0.1:4096` from its start (ts-0198); the check is expected to report that port for it, and
  the record keeps it. Tested with a fake source and with the real `lsof` against a listener a fake child opens on
  127.0.0.1.

**Tests added (each written first and seen failing for the right reason: the stubs said "not built" or refused
everything, or the target did not compile for the missing field)**

- `host/tests/adapters/acp/permission.rs`: paths in order, no locations, malformed locations, paths held while pending.
- `host/tests/adapters/acp/ask_permission.rs`: over-the-child and pure cases (inside, outside, no path, edit, command,
  symlink escape, `..`, sibling prefix, swapped link, Cancel with no `allow_once`, never `allow_always`).
- `host/tests/adapters/acp/ask_profile.rs`: environment, opencode, `env` conflicts, cwd, command lookup, flags,
  `session/new` content, the probe over the fake child.
- `host/tests/listeners.rs`: parser cases, one real `lsof` on the test's own 127.0.0.1 listener, none for a sleeping
  child, `ListenerCheck::system()`.
- `host/tests/adapters/claude/ask_run/acp.rs`: the daemon end to end (finish, read event, cancel, timeout, no HTTP MCP,
  handshake error, crash, missing command, the endpoint call reaching a fake window with the header, token confinement,
  environment oracle for a plain agent and for opencode, opencode conflict, refused flag, permissions over the wire,
  listener records with a fake source, a failing source, an ended agent, and the real `lsof`). `ask_run.rs`: the old
  "profile is not built" test was replaced; a Claude ask records `listeners: null`.
- `app/test/ask-chip.test.ts`: an ACP read `tool_call` with a title and no `input` counts as a read and clears "No files
  were read".

**Checks** (run one at a time, after `cargo fmt --all`):

- `cargo build --workspace`: ok.
- `cargo clippy --workspace --all-targets -- -D warnings`: no issues (one `type_complexity` in the new daemon test was
  fixed with a `type Call`).
- `cargo clippy -p collide-app --features test-bridge -- -D warnings`: no issues.
- `cargo fmt --all --check`: clean.
- `cargo nextest run --workspace --no-fail-fast`: 5469 run, 5468 passed, 1 failed, 1 skipped. The one failure,
  `base_env::ending_the_sessions_kills_a_capture_that_is_still_running`, ran while `pnpm typecheck`, vitest and the
  names check ran at the same time; run alone it passed (1 run, 1 passed). It does not touch this item.
- `pnpm typecheck`: all packages done.
- `cd app && npx vitest run`: 70 files, 1553 tests passed.
- `cargo run -p collide-checks -- names`: ok.

**Decisions**

- A handshake that cannot go on (HTTP refusal, initialize or session error, malformed answer, model not offered or not
  set) stops the child at once, so the ask does not wait for the timeout; the HTTP refusal has the plain text "this
  agent cannot use HTTP MCP servers (`<agent>`: the agent says no|unknown)".
- The first prompt was the request as typed; the review fix below sends Collide's fixed ask prompt ahead of it.
- No ask-folder file is written for an ACP ask (there is no token file to remove).
- ACP tool calls with no `input` are not listed under `tool_calls` in the record (only calls with input are, as for
  Claude).

**Review fix: the fixed ask prompt for ACP.** The first `session/prompt` is `ask_first_prompt(request)` in
`host/src/adapters/acp/ask.rs`: `ACP_ASK_PROMPT`, a blank line, "The request:", then the request as typed, in one text
block (the session writes one block for a first prompt; a plain separator is the plainer choice than changing it for
two). `ACP_ASK_PROMPT` is Claude's prompt with only its second sentence made generic ("your read and search tools");
every other sentence is shared through the `ask_prompt!` macro in `host/src/ask_prompt.rs`, which both `ASK_PROMPT` and
`ACP_ASK_PROMPT` expand. Claude's `ASK_PROMPT` is byte-identical (a new test pins its full text, and passed before and
after). The record and events never held the request (the record has no request field), so they hold neither the
composed prompt nor the request; a test shows the record and events do not contain the prompt. Tests written first and
red: the first-prompt text in `ask_profile.rs` and in the daemon test, and the sentence-by-sentence comparison. Rerun:
clippy clean, `cargo fmt --all --check` clean, names ok, nextest 5472 run, 5472 passed, 1 skipped (nothing else
running). No schema changed, so no `pnpm gen`.

### Reviewed

- The ask token is in the phase journal (`data/runs/<ask>/ask/journal`), because the shim journals `session/new`
  before the child reads it. Kept: the ask token is dead when the ask ends (0.2), and the journal is the shim's replay
  file in the daemon's own folder. It is in no argv, environment, log, record or event.
- Review fix: an ACP ask sends Collide's fixed ask prompt ahead of the request, since ACP has no system prompt; one
  macro holds the text for both adapters (`host/src/ask_prompt.rs`).
- Still unverified: `task` as an opencode permission key, and the whole configuration against a real opencode. The
  Test-this-agent probe (`ts-0209-kb`) is what shows it.
