# Agent Orchestrator: what, if anything, Collide should take

Date: 2026-12-16. Read-only research. Source: `OrchestratorInc/agent-orchestrator` (inspected in a local checkout at `/private/tmp/claude-501/s/942906259960/scratchpad/ext-agent-orchestrator/repo`). Read as data; nothing from it was run. Labels: **measured** (read directly in code or docs), **inferred**, **unmeasured**.

Collide references: `IMPLEMENTATION_PLAN.md` (revision 43), `host/src/shim.rs`, `host/src/base_env.rs`, `host/src/event_hub.rs`, `host/src/adapters/readonly_reviewer.rs`, `host/src/adapters/acp/`, `core/src/presence.rs`, `packs/github/src/`, and epics `ep-009-pm` / `ep-010-vc`.

---

## 1. What Agent Orchestrator is

- **Model**: Long-running Go daemon (`backend/internal/`) + Electron/React desktop UI + Expo mobile companion + `ao` CLI supervising fleets of parallel coding-agent sessions in isolated Git worktrees (`docs/architecture.md`).
- **Orientation**: Session- and PR-centric (spawn many agents, supervise terminals/chats, track GitHub/GitLab PR checks and review comments). Unlike Collide, AO has no pack-defined task workflows, no structured review adjudicator/acceptance gate (`core/src/review_loop.rs`), and no OS-level whole-process containment for interactive reviewers yet (`docs/adr/0002-secure-interactive-reviewer-gateway.md`).

### Where Collide is already equal or stronger (measured)

1. **OS-level process detachment (`host/src/shim.rs`)**: Collide already owns every child in a per-child `setsid` shim that survives daemon restarts, reaps strictly via `wait4`, handles `ENOSPC` without killing the child (`ExitKeeper`), and wakes the daemon on exit (`ensure_daemon`). AO's detached `ao chat-host` does not wake a stopped daemon on exit.
2. **Finder/launchd base-environment capture (`host/src/base_env.rs`)**: Collide already runs `$SHELL -l -i -c 'env -0'` between nonce markers with a `10s` timeout, `1 MiB` output cap, `CaptureSessions` teardown on daemon stop, `ALWAYS_STRIPPED`, and `for_scrubbed_child`.
3. **Whole-process reviewer containment (`host/src/adapters/readonly_reviewer.rs`)**: Collide already enforces Stage 3f Seatbelt `(deny file-write* (subpath <worktree>))` + loopback egress proxy for Codex and Gemini reviewers (`ts-0330-hq`). AO's ADR 0002 explicitly leaves platform sandbox isolation as future work.
4. **Event streaming & backpressure (`host/src/event_hub.rs`)**: Collide's bounded per-connection `sync_channel` with `overflowed` disconnect and `seq` deduplication avoids SQLite CDC polling latency and lock contention (`backend/internal/cdc/poller.go`).

---

## 2. Ideas worth taking (and what to defer)

### A. Neutral-directory & git-hygiene isolation for read-only reviewers
- **What (measured, `docs/adr/0002-secure-interactive-reviewer-gateway.md`, `backend/internal/reviewgateway/gateway.go`)**: AO never runs an interactive reviewer CLI with the worker checkout as its `cwd`. It launches reviewers in a private neutral working directory with an empty Git-hooks directory and isolated config/state/cache roots, and forces git operations through fixed argv (`-c core.hooksPath=/dev/null`, `--no-ext-diff`, `--no-textconv`, no pager, no optional locks).
- **Collide's side (measured)**: `host/src/adapters/readonly_reviewer.rs` (`ts-0330-hq`) sets `cwd: request.cwd.clone()` (the worker's worktree). Seatbelt blocks writes to the worktree, but launching Codex/Gemini with `cwd = worktree` still exposes the reviewer to untrusted `.git/config` (`core.hooksPath`, `diff.external`, `textconv`, `core.fsmonitor`) and workspace plugin/MCP auto-discovery.
- **Verdict**: **adopt** now as **`ts-0336-rv`** (`ep-010-vc`). Inject git-hygiene env vars (`GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_CONFIG_COUNT` disabling `core.hooksPath`, `diff.external`, `core.fsmonitor`, `core.pager`), isolate `XDG_CONFIG_HOME`/`XDG_CACHE_HOME` to a per-phase neutral temp dir, and evaluate moving `cwd` to a neutral temp dir while passing the read-only worktree path explicitly.
- **Cheapest test**: Plant a `.git/config` with `diff.external` and `core.hooksPath` in a temp worktree and verify a fake-binary / real-git reviewer run never executes them.

### B. Run-bound macOS Stay Awake ownership
- **What (measured, `docs/adr/0006-desktop-awake.md`)**: AO manages macOS idle wake via bounded-deadline `caffeinate` / IOPM assertions tied to active runs, with rolling renewal (`7.5s` renewal margin, `5s` max overlap), conservative earliest-deadline expiration (so a stalled daemon never leaves the machine awake indefinitely), a `10%` battery safety floor (`3%` hysteresis), and never resurrecting manual wake requests after daemon restart.
- **Collide's side (measured)**: Zero `caffeinate` / IOPM wake management exists in `core/src` or `host/src`. Unattended or long-running Stage 10/11 runs on a MacBook stall when macOS idle-sleeps.
- **Verdict**: **adopt** as **`ts-0337-aw`** (`ep-009-pm`), strictly opt-in in Settings (matching `ts-0332-mz`), behind a cross-OS trait with macOS `caffeinate -i -t <secs> -w <daemon_pid>` shipping first.
- **Cheapest test**: Unit tests with fake clock + fake `caffeinate`/battery probe verifying rolling renewal, earliest-deadline expiry, battery-floor withdrawal + hysteresis, and zero leaked child processes on shutdown; plus one manual macOS `pmset -g assertions` check.

### C. Protocol-aware ACP relay & bounded journal for stateful reattach
- **What (measured, `docs/adr/0003-persistent-chat-provider-host.md`, `backend/internal/adapters/chatdriver/persistenthost/acp_relay.go`)**: Remaps daemon JSON-RPC request IDs to host-owned monotonic wire IDs, caches `initialize`/`session/new` snapshots so a replacement daemon doesn't re-initialize, assigns host-stable interaction IDs for pending permission/elicitation requests, bounds per-prompt journal growth (`256 MiB`), and retains terminal prompt results until the daemon ACKs after durable store commit.
- **Collide's side (measured)**: `host/src/shim.rs` journals raw lines with no size cap, and `host/src/adapters/acp/mod.rs` notes `session/load` resume is not built yet.
- **Verdict**: **defer to Stage 9e / 3g** (when long-lived interactive ACP runs need seamless `collide-host` restart survival). Keep `shim.rs` as the OS process supervisor and layer stateful ACP relay + bounded journal on top.

### D. Per-harness ACP binding policy & launch-fixed setter validation
- **What (measured, `docs/harnesses/acp-bindings.md`, `backend/internal/adapters/chatdriver/acp/permissions.go`)**: Generalizes `allow_once`-only auto-replies (which Collide already does for asks in `host/src/adapters/acp/ask.rs`) so permission downgrades take effect immediately; rejects mid-session mode changes with `ErrACPSetterUnsupported` on launch-fixed harnesses (Goose, Cline, Gemini); suppresses native agent switchers that drop standing instructions (Kilo `mode: "primary"`, Kiro, Gemini); probes minimum CLI version for `session/load` and BYOK auth traps.
- **Collide's side (measured)**: `host/src/adapters/acp/ask.rs` hardcodes `opencode` quirks only; no general `AcpBindingPolicy` exists yet for Stage 3g mutating ACP runs.
- **Verdict**: **defer to Stage 3g** (capture in `IMPLEMENTATION_PLAN.md` when Stage 3g opens).

### E. View-lease process hibernation for idle interactive sessions
- **What (measured, `docs/architecture.md` "Chat hibernation boundary")**: Stops idle, settled provider processes after a `30s` abandoned view lease (renewed every `10s` while the tab is open) when native resume is supported and no approval/turn is pending; records `hibernated_at` as a process boundary rather than a board status; wakes transparently on tab focus or new prompt.
- **Collide's side (measured)**: No idle process hibernation yet.
- **Verdict**: **defer to Stage 9e / 11** once multi-session interactive queues are live.

### F. Provider node-ID primary identity & post-tool `CreatedPRURLs` attribution
- **What (measured, `docs/scm-observer.md`)**: Keys PRs by immutable provider node ID + a `pr_url_alias` table (preventing repo-rename breakage) and attributes PRs created on arbitrary topic branches by parsing `gh pr create` output in post-tool hooks rather than relying solely on branch-prefix naming.
- **Collide's side (measured)**: `packs/github/src/provider.ts` currently reports repo renames as not-found errors; Stage 11 will add PR write-back.
- **Verdict**: **defer to Stage 11** (PR write-back and tracking).

### G. Login-shell `PATH` pinning against user rc clobbering
- **What (measured, `docs/daemon-environment.md`)**: Uses thin `ZDOTDIR`/`BASH_ENV` wrappers so login shells spawned *by an agent* don't prepend stale Homebrew/npm binaries ahead of the app's pinned bin dir, plus a `doctor` check verifying which binary wins.
- **Collide's side (measured)**: `host/src/base_env.rs` handles Finder/launchd capture well; only needed if Collide ships a pinned CLI/shim on `PATH` that agent login shells invoke.
- **Verdict**: **defer to Stage 7 / 10** (verify empirically when gates/hooks invoke Collide binaries).

### H. Attention leases & UI design-system lint rules
- **Attention leases (measured, `backend/internal/attention/tracker.go`)**: Zero-goroutine `75s`-TTL desktop focus leases (pruned on read, cleared on blur/quit) kept strictly separate from run launch policy (`core/src/presence.rs`). **Verdict**: **adapt inside `ts-0332-mz`** when optional notifications land.
- **UI design-system lint rules (measured, `frontend/oxlint-plugin-ao/index.mjs`)**: 7 custom Oxlint rules guarding against raw `<button>`, decorative gradients, uppercase labels, and unexplained suppressions. **Verdict**: **skip for now** — only worth adding if agent-written UI changes start visibly drifting off Collide's Revision 38 design system.
