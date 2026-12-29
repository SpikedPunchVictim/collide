# Spike: Antigravity CLI (`agy`) as a Collide builder (`ts-0500-kn`)

Measured on **2026-12-29** against **`agy 1.6.5`** (`/Users/spikedpunchvictim/.local/bin/agy`, macOS arm64) under the
owner's **$50 cap**. `gemini` CLI is not installed on this machine, so Gemini CLI findings remain unmeasured.

## Recommendation

**Drive `agy acp --stdio`, not `agy --print` or Gemini CLI.**

- `agy acp --stdio` speaks native Agent Client Protocol (ACP) JSON-RPC over stdio, matching Collide's existing
  `host/src/adapters/acp/` adapter with minimal new plumbing.
- In print mode (`agy --no-server -p ...`), `agy` silently executed shell commands even when absent from
  `permissions.allow` and even when `--settings` passed `permissions.deny`.
- In ACP mode, `agy` always emitted `session/request_permission` with only `allow_once` and `reject_once` (no
  "always allow" option), matching Collide's permission model directly.

## Measurements

### 1. Headless start
- **ACP mode (recommended):** `agy acp --stdio --disable-telemetry` (supports `--process-per-session`, `--sandbox`,
  `--add-dir`, `--app-data-dir`, `--gemini-dir`, `--include-default-customizations`, `--login`, `--cloud_code_endpoint`).
  `initialize` returned `protocolVersion: 1`, `agentInfo: { name: "Antigravity ACP Server", version: "1.6.5" }`,
  `loadSession: true`, `sessionCapabilities: { resume, close, load, list, additionalDirectories, fork }`,
  `mcpCapabilities: { http: true }`, and `_meta.antigravity: { tier, systemPrompt.append, autoReview, turnUsage }`.
- **Print mode:** `agy --no-server -p '<prompt>' --output-format stream-json --model <id>` streams NDJSON events
  (`init`, `step_update`, `result`). Note: `--print` consumes the immediately following token as the prompt, so
  `-p "<prompt>"` must keep the prompt attached and put `--output-format` elsewhere.

### 2. Permission requests
- **ACP mode:** `session/prompt` asking to run `echo agy-perm-test` emitted `tool_call` (`name: "run_command"`,
  `kind: "execute"`, `args`, `rawInput`) followed by `session/request_permission` with exactly two options:
  - `{ optionId: "allow", name: "Allow", kind: "allow_once" }`
  - `{ optionId: "deny", name: "Deny", kind: "reject_once" }`
  Sending `{ outcome: { outcome: "selected", optionId: "deny" } }` denied cleanly.
- **Print mode:** No permission prompt or refusal; commands executed immediately.

### 3. Session resume
- **ACP mode:** Both `session/resume` and `session/load` succeeded for session `7fbce35d-2150-4a0b-94b4-c2dd4133852f`
  in a fresh `agy acp --stdio` process, returning the session's `availableModels`.
- **Print mode:** Turn 1 (`--conversation` returned as `160d7ec3-7836-40cc-b04f-dd159f309fe5`) remembered `mango-71`;
  turn 2 with `--no-server --conversation 160d7ec3-...` returned `mango-71` (`num_turns: 2`).

### 4. Tokens, cost, and quota
- **No USD cost is reported** by either mode.
- **Print mode `result.usage`:** `{ input_tokens, output_tokens, thinking_tokens, cache_read_tokens, total_tokens }`,
  plus `duration_seconds` and `num_turns`.
- **ACP mode `session/update` (`usage_update`):** `{ used, size: 1048576, _meta: { antigravity: { turnUsage:
  { inputTokens, outputTokens, cachedReadTokens, cachedWriteTokens, thoughtTokens, totalTokens } } } }`.
- **Quota:** `agy usage` reports weekly and 5-hour remaining percentages separately for Gemini models and
  Claude/GPT models. All probes in this spike moved Gemini Weekly 95% → 94% and Five-Hour 98% → 97%.

### 5. Sign-in and state
- ACP `initialize` advertises two `authMethods`: `oauth-personal` ("Continue with Google") and `gemini-api-key`.
- Interactive login: `agy login` or `agy acp --login`.
- On macOS, state lives under `~/.gemini/antigravity-cli/` (`antigravity-oauth-token` mode `0600`, `settings.json`,
  `conversations/`, `conversation_summaries.db`, `brain/`, `log/`). Top-level `settings.json` keys observed:
  `allowNonWorkspaceAccess`, `model`, `permissions` (`allow`), `statusLine`, `title`, `trustedWorkspaces`.

### 6. Models (23 listed by `agy models` and ACP `session/new`)
- Gemini: `gemini-4-neon-{low,medium,high,xhigh}`, `gemini-4-carbon-{low,medium,high}`,
  `gemini-helium-{low,medium,high,xhigh}`, `gemini-4-hydrogen-{low,medium,high,xhigh}`,
  `gemini-pro-orchestrator`, `gemini-pro-orchestrator-neon`.
- Third-party: `claude-opus-5-5-{low,medium,high}`, `claude-sonnet-5-5-{low,medium,high}`.

### 7. Proxy and Stage 3f containment
- `agy --no-server -p ...` **honors `HTTPS_PROXY` / `HTTP_PROXY` / `NO_PROXY`**. Against a local refusing proxy,
  it attempted exactly three hosts on startup:
  - `daily-cloudcode-pa.googleapis.com:443` (`POST /v1internal:loadCodeAssist` + model traffic)
  - `www.googleapis.com:443` (auth/account)
  - `play.googleapis.com:443` (telemetry)
- Note: `agy acp --stdio --disable-telemetry` made zero network connections during `initialize` (lazy until auth/prompt).
- Keep `agy`'s own `--sandbox` flag **off** when running inside Stage 3f's sandbox (one sandbox, never two).
- **Not yet tested:** running `agy acp` end-to-end through Stage 3f's full seatbelt/proxy profile with allowed hosts.

### 8. Never-list enforcement
- **Print mode failed the never-list test:**
  - `{"permissions":{"deny":["run_command","command:echo*","Bash(echo *)"],"allow":[]}}` still ran `echo`.
  - `{"permissions":{"deny":["command(echo*)","RunCommand(*)","Bash(*)"],"allow":[]}}` still ran `echo`
    (`echo` was not present in the user's `settings.json` `allow` list, and no wildcard `command(*)` existed).
  - `/usr/bin/printf` also ran with no matching `allow` entry.
- **Implication for `ts-0501-xw`:** Do **not** rely on `agy`'s `--settings` `permissions.deny` alone for the
  never-list. Drive `agy acp --stdio` and enforce the never-list in Collide's own ACP permission handler (auto-replying
  `deny` on matching `session/request_permission` tool calls before queueing) alongside Stage 3f's OS sandbox.

## Open gaps for `ts-0500-kn`
- `gemini` CLI is not installed on this machine (cannot measure directly).
- End-to-end run of `agy acp` inside Stage 3f's full macOS seatbelt + proxy profile and an opt-in ignored Rust spike
  harness (matching `spike_3f.rs`) are not written yet.
