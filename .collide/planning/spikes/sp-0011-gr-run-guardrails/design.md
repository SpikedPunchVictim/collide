# S14 design study: guardrails for many harnesses

A design study beside spike S14 (`record.md`, `README.md`, `scripts/` in this folder). S14 measures Claude Code's
permission request, `--permission-mode auto` with a stdio host, Seatbelt containment of git, cargo and node, Claude
under its own sandbox and under an outer profile, and egress through a local allowlisting proxy. This file maps where
a guardrail can sit in any harness's run, compares the harnesses and tools, and proposes a layered design. It builds
nothing and changes no plan text.

Written 2026-12-01, against the owner's decision of the same day: guardrails in layers. (1) Answers, for agents that
ask: "Allow `<program> …` for this run" (held for the run, never saved) and an auto mode (for Claude runs, Claude
Code's own classifier); the default stays Ask until measured, with a user setting for it. (2) Containment for any
agent: an OS sandbox limiting writes, credential reads and network. (3) An agent that never asks may run, with a
warning.

**Labels.** **M** = measured: observed in this repository's code (file and symbol named) or in a spike record or an
owner run (named). **D** = documented: the source key in brackets resolves to a URL under Sources, read 2026-12-01.
**I** = inferred: my reading, with the reason when it is not obvious. "Unknown" means the docs say nothing.

## 0. Summary

- Only an OS sandbox (or a container) is a security boundary. Permission answers, rules, hooks, auto mode, a shell
  shim and an unenforced proxy are guardrails: they stop accidents and a confused agent, slow an injected one, and do
  not stop a hostile one. The plan's "guardrails, not a security boundary" stays true of them; what changes is that a
  boundary gets built.
- Program-level allows are close to allow-all on a dev box, because the agent can edit what the allowed program runs
  (package scripts, `build.rs`, a Makefile, tests) (I). So "Allow `<program> …` for this run" is safe enough only
  inside containment, and the design says so in the UI.
- One deterministic policy engine in the daemon decides each request it sees, before the Queue. It parses shell
  commands into a plain subset; anything outside the subset is never allowed by a rule. Run-scoped allows live in the
  daemon and the run record, never in a harness file.
- Containment is a per-run Seatbelt profile applied by the shim to the whole process tree (bubblewrap on Linux later),
  plus a per-run egress proxy that the sandbox makes the only way out. It needs care at three places the obvious
  profile misses: the main checkout's shared `.git` (hooks and config), the harness's own user-level settings, and the
  harness credential the agent's own shell can then read.
- Secrets: scrub secret-shaped variables from the environment now (today every child gets the owner's whole login
  environment, M). Injecting a key at the proxy hop is feasible for model API keys behind a base-URL override, and not
  for subscription logins the harness refreshes itself (I).
- No new runtime dependency is needed for the first layers. Of the tools in the owner's notes, none is worth shipping:
  NeMo Guardrails and OpenGuardrails are the closest in idea and are Python or Node; LLM Guard is archived. Borrow
  ideas; keep red-team tests as Collide's own deterministic fixtures.

## 1. Enforcement points

Where a guardrail can sit in a run, whatever the harness. "Boundary" means it holds against an agent that is trying.

| # | point | sees | can stop | bypassed by | boundary |
|---|---|---|---|---|---|
| P1 | before launch: launch spec (argv, env, cwd, config snapshot, worktree) | what the child starts with | secrets in env; unapproved config, hooks and MCP servers (the snapshot line) | everything on disk: credential files, keychain, ssh-agent socket, harness user settings | no |
| P2 | the harness's own permission request (Claude `can_use_tool`, ACP `session/request_permission`, Codex app-server approvals) | one tool call the harness chose to ask about, with whatever input it sends | that call; Claude can also rewrite its input | calls the harness does not ask about; what an allowed command does; a harness that never asks | no |
| P3 | harness hooks (Claude `PreToolUse`, Codex `PreToolUse`, Gemini `BeforeTool`, opencode plugin, pi `tool_call` extension) | every call of a hooked tool, including ones its rules allow | that call, with a reason the model reads | fail-open defaults; unhooked tools; same blindness to what an allowed command does | no |
| P4 | a shell shim Collide controls (`PATH` first, `SHELL`) | argv of programs found through `PATH` | those programs, with a friendly message | absolute paths, interpreters, `env -i`, login shells that reset `PATH` | no |
| P5 | the network egress proxy | host and port of each connection (CONNECT, SNI); no content unless TLS is terminated | connections to hosts not allowed | without P6: anything that ignores proxy variables. With P6: data sent to an allowed host | only with P6 |
| P6 | the OS sandbox around the whole process tree | file opens, connects, execs, IPC lookups | reads, writes and connections outside the profile, for the harness and everything it starts | what the profile must allow; allowed IPC services; kernel and OS bugs; effects that land later, outside the sandbox | yes, within its profile |
| P7 | MCP traffic Collide serves (`ui_tools` today; a gateway later) | full arguments and results of those tools | calls to them | MCP servers not routed through Collide | for its own tools |
| P8 | after the fact: audit (shim journal, run record) and diff review at accept | everything that left a trace in the stream or the diff | a merge | effects outside git that already happened; files the owner later runs that review misses | no (detection) |

Notes per point:

- **P1.** Every child gets the captured login-shell environment minus five terminal and launchd names and the runtime
  mark, and the adapter's strip (Claude: `CLAUDECODE` and every `CLAUDE_*`) (M: `host/src/base_env.rs`
  `ALWAYS_STRIPPED`, `host/src/adapters/claude/mod.rs` `STRIPPED_PREFIXES`). So a `GITHUB_TOKEN`, `AWS_*`,
  `NPM_TOKEN` or `SSH_AUTH_SOCK` in the owner's shell profile reaches the agent and every command it runs. The
  snapshot line already keeps worktree settings, hooks and MCP servers out for Claude (M: plan 0.3, S1).
- **P2.** What arrives differs by harness (section 2). Claude sends the full input (M: S1, S9). opencode sent
  `rawInput: {}` for a Bash call (M: S7); its source builds `rawInput` from metadata plus `cwd` and puts the command
  in the title (D [o8]), so this needs a re-measure on the installed version. Gemini sends no `rawInput` (D [m5]).
  Claude asks nothing for a skill whose frontmatter has `allowed-tools` (M: `ts-0107-rj`) or for what its own rules
  allow, such as `Bash(collide:*)` (M: `host/src/adapters/claude/launch.rs` `ALLOWED_TOOLS`).
- **P3.** Claude command hooks fail open on exit 1, invalid JSON and timeout (M: S9 on 2.1.325; D [c3]). Since 2.1.295
  a `command`, `http` or `mcp_tool` hook may set `"onFailure": "block"` so a failure blocks the call (D [c3]); Collide
  has not measured it. Codex hooks cannot `ask` and do not see hosted tools such as web search (D [x4]). Gemini hooks
  fail open on any exit code other than 0 and 2 (D [m4]). A hook runs inside the agent's process tree, so under P6 it
  needs the daemon socket allowed.
- **P4.** Each run already has `collide` first on `PATH`, from a `bin/` in its run folder (M: plan 0.2, The socket
  requires a per-client token). A wrapper there can count programs and refuse `git push` with a helpful message. It
  stops nothing that types `/usr/bin/git`.
- **P5.** Node's built-in `fetch` ignores proxy variables unless `NODE_USE_ENV_PROXY=1` or code opts in (D [n1]); Bun
  and Rust's `reqwest` honour them by default (D [n2], [n3]). So "set `HTTPS_PROXY`" alone leaves holes in the tools an
  agent runs; P6 turns the hole into a failure instead of a bypass.
- **P6.** The profile has to allow what the harness itself needs: its credential, its state folder, toolchain caches.
  Each allowance is something the agent's shell gets too, because the profile is inherited by the whole tree (I). The
  points where that matters are in 4.4.
- **P7.** Claude's own sandbox does not cover local MCP servers (D [c4]); a Collide sandbox around the whole tree does
  (I).
- **P8.** The shim journals every byte both ways (M: plan 0.2). Accept flags the protected files (M: plan 0.9). Files
  that run code when the owner next works in the checkout are wider than that list: `package.json` scripts,
  `Makefile`, `.envrc`, `.vscode/tasks.json`, `.github/workflows/`, `.husky/`, `.pre-commit-config.yaml`,
  `.gemini/`, `.codex/`, `.opencode/` (I).

## 2. Harness matrix

### 2a. Asking, protocols and hooks

| harness | asks before shell by default | how a host gets the ask | input at request | answer options | make it ask per launch | hooks that can block |
|---|---|---|---|---|---|---|
| Claude Code 2.1.334 | yes, in `default` (D [c1]) | stdio control protocol `can_use_tool` (M: S1) | full input, suggestions, decision reason, blocked path (M: S1; D [c8]) | allow (+`updatedInput`, `updatedPermissions` incl. `destination: session`), deny (+message, `interrupt`) (D [c8]) | `--permission-prompts host --permission-prompt-tool stdio` and the snapshot settings (M: plan 0.3) | `PreToolUse` allow/deny/ask/defer; fail open unless `onFailure: block` (D [c3]; M: S9) |
| Codex CLI 0.173 | in a git repo: `workspace-write` + `on-request`, so commands inside its sandbox run unasked and the model asks to escalate (D [x1]) | `codex app-server` JSON-RPC `item/commandExecution/requestApproval`, `item/fileChange/requestApproval` (D [x3]); `codex exec` handling of approvals unknown | `command`, `cwd`, parsed `commandActions`, proposed rule amendment, network context (D [x3]) | `accept`, `acceptForSession`, `decline`, `cancel`, rule amendment (D [x3]) | `approval_policy` (`on-request`, `never`, `granular`); execpolicy `prompt` rules, experimental (D [x1], [x6]) | `PreToolUse` allow/deny/`updatedInput`, no `ask`; hosted tools unhooked (D [x4]) |
| opencode (1.1.56 installed; 1.19 / 2.4 current) | no: most tools allow by default (D [o2]); asks for nothing it is configured to allow (M: S6) | ACP `session/request_permission` (M: S7); `opencode serve` HTTP permission endpoints (D [o3]) | `rawInput: {}` for Bash (M: S7); source suggests the command is in the title (D [o8]) | allow_once, allow_always (V2 saves it project-wide), reject_once (D [o8], [o1]) | `OPENCODE_CONFIG_CONTENT`, `OPENCODE_PERMISSION` (D [o7]); managed config outranks them | V1 plugin `tool.execute.before` throws; V2 `permission.hook("evaluate")` deny (D [o6], [o1]) |
| goose 1.61 | no: `GOOSE_MODE=auto` runs everything (D [g1]) | ACP `goose acp`; `goose serve` ACP over HTTP (D [g3]) | unknown; integrators report `kind: other` and a "tool · summary" title (I) | all four kinds, per integrators (I) | `GOOSE_MODE=approve` or `smart_approve` (D [g1]) | none found |
| Gemini CLI 0.71 | yes, write and shell tools ask (D [m1], [m2]) | ACP `gemini --acp` (D [m5]); headless `-p` turns asks into denials (D [m5], source) | no `rawInput`; title, content, locations, kind (D [m5], source) | allow_once, reject_once, allow_always "for this session" (D [m5], source) | policy TOML via `--admin-policy` (ignored if the system policy folder has files) or `GEMINI_CLI_SYSTEM_SETTINGS_PATH` (D [m2]) | `BeforeTool`; exit 2 or `decision: deny` blocks; other failures proceed (D [m4]) |
| pi 1.7 | never: "doesn't ask before each tool call" (D [p1]) | none. A gate extension's `ctx.ui.confirm` reaches an RPC-mode host as `extension_ui_request` (D [p5]; the flow is I) | the extension sees `event.input` (D [p3]) | the extension's own (`block`, `reason`) | `-ne -e <gate.ts> --agent-dir <dir>` loads only the given extension (D [p3], [p4]; combined recipe I) | `tool_call` returns `{block: true, reason}`; docs say gates "should fail closed" (D [p3]) |

### 2b. Containment, network and credentials

| harness | own sandbox, per launch | proxy variables | credentials live in | under an outer sandbox | base URL override | config folder override | ACP |
|---|---|---|---|---|---|---|---|
| Claude Code | Bash, PowerShell and Monitor and their children only; Seatbelt / bubblewrap+socat; `--settings '{"sandbox":{"enabled":true,...}}'`, `failIfUnavailable`; not Read, Edit, WebFetch, hooks, MCP (D [c4]) | yes, plus `NODE_EXTRA_CA_CERTS`, mTLS (D [c5]) | macOS Keychain; Linux `~/.claude/.credentials.json`; `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `apiKeyHelper`, `CLAUDE_CODE_OAUTH_TOKEN` (D [c6]) | needs the keychain service and a writable `~/.claude` (I; S14 measures) | `ANTHROPIC_BASE_URL` with gateway token (D [c7]) | `CLAUDE_CONFIG_DIR` (D [c6]) | adapter `claude-agent-acp`, Apache-2.0 (D [c10]) |
| Codex CLI | every command; Seatbelt (`sandbox-exec`) / bubblewrap+seccomp; `--sandbox workspace-write`, network off; `.git`, `.codex`, `.aws` stay read-only; standalone `codex sandbox macos` (D [x1], [x2]) | yes, third-party sources only (I) | `~/.codex/auth.json` (plain text) or keyring; `OPENAI_API_KEY`, `CODEX_API_KEY` (D [x5]) | nested Seatbelt unknown | `model_providers.<id>.base_url` + `env_key` (D [x5]) | `CODEX_HOME` (D [x5]) | adapter `codex-acp`, Apache-2.0 (D [x9]) |
| opencode | none; shell "runs with the host user's filesystem, process, and network authority" (D [o1]) | yes; `NO_PROXY=localhost` required (D [o4]) | `~/.local/share/opencode/auth.json`; provider env vars (D [o5]) | needs its data folder writable (I) | `provider.<id>.options.baseURL` (D [o5]) | `OPENCODE_CONFIG_DIR` (D [o7]) | native |
| goose | macOS Seatbelt for goosed and Desktop, `GOOSE_SANDBOX=true`, proxy with a blocklist (I: search summary only [g4]); CLI and `goose acp` unknown | yes (D [g1]) | system keyring, `secrets.yaml` fallback; provider env vars (D [g5]) | keyring needs the keychain service on macOS (I) | `ANTHROPIC_HOST`, `OPENAI_HOST`, custom providers (D [g5]) | `GOOSE_PATH_ROOT` (D [g1]) | native |
| Gemini CLI | whole CLI in `sandbox-exec` or a container: `--sandbox`, `GEMINI_SANDBOX=sandbox-exec|docker|podman|runsc|lxc`; Seatbelt profiles `permissive-open` (default) to `strict-proxied` (D [m3]) | env only (D [m5], source) | `GEMINI_API_KEY`; OAuth cached, path undocumented; `.env` read from `.gemini/.env` upward (D [m1]) | nested Seatbelt unknown | `GOOGLE_GEMINI_BASE_URL` (D [m1]) | `GEMINI_CLI_HOME` (D [m1]) | native |
| pi | none; docs point to containers (D [p1], [p7]) | yes, undici `EnvHttpProxyAgent` (D [p8]) | `~/.pi/agent/auth.json` (keys and OAuth); provider env vars (D [p9]) | needs its agent folder (I) | `models.json` `baseUrl` (D [p9]) | `--agent-dir`, `PI_CODING_AGENT_DIR` (D [p4]) | community adapter `pi-acp`, MIT, "MVP", no permission requests (D [p6]; I) |

### 2c. Others Collide is likely to meet

| harness | licence | asks by default | host protocol | blocking hooks | own sandbox |
|---|---|---|---|---|---|
| GitHub Copilot CLI | proprietary (I) | yes | ACP `copilot --acp`, preview | `preToolUse` allow/deny/ask; timeouts fail open | `/sandbox`, mechanism undocumented (D [k1]) |
| Cline CLI | Apache-2.0 | interactive yes; headless prompt runs auto-approve | ACP `cline --acp` | `PreToolUse` `cancel`; `--hooks-dir` per launch | none documented (D [k2]) |
| Qwen Code | Apache-2.0 | yes | ACP `qwen --acp` | `PreToolUse` deny | Seatbelt with `*-proxied` profiles, containers, bwrap/Landlock (D [k3]) |
| Kimi Code CLI | MIT | unknown | ACP `kimi acp` | lifecycle hooks gate tool calls | none documented (D [k4]) |
| Cursor CLI | proprietary (I) | configurable | ACP `agent acp`; forum reports of denies not honoured under ACP (I: docs redirected, unverified) | `beforeShellExecution` | `sandbox.json` (I) |
| Amp | proprietary (I) | configurable, with a "delegate" helper | none (not on the ACP list) | plugin `tool.call` reject | unknown (D [k5]) |
| Crush | FSL-1.1-MIT | yes; `--yolo` skips | none (`crush serve`) | preliminary | none: "Crush doesn't sandbox" (D [k6]) |

The ACP agents page lists 54 agents; Claude, Codex and pi are via adapters (D [a1]).

### 2d. What the matrix says

- **Asking is not uniform.** Claude asks per call; Codex asks only to escalate past its own sandbox; opencode and goose
  ask nothing by default and must be configured to; pi never asks. A host that relies on asks covers each harness
  differently (D, rows above).
- **The input a host sees is not uniform.** Claude and Codex send the command (Codex parsed). opencode, goose and
  Gemini send a title, or nothing usable, at request time. So Collide's command rules are reliable only for Claude and
  Codex; for the others, Collide renders its rules into the harness's own policy (opencode permission JSON, Gemini
  policy TOML) or a hook (I).
- **Every ACP harness except pi offers an "always" option.** Collide never picks one (plan 0.3); opencode V2 would save
  it project-wide (D [o1]).
- **Own sandboxes differ in reach.** Claude's covers Bash only; Codex's and Gemini's cover every command; opencode and
  pi have none. Collide's outer sandbox is the only layer the same for all (I).
- **Every harness reads a long-lived credential from the home folder or the keychain**, and every one can relocate its
  config folder. Relocation per run closes one persistence hole (4.4); the credential stays readable to the tree
  unless it moves out (4.6) (I).
- **Every harness honours proxy variables for its own model traffic** (D for five; I for Codex). The commands it runs
  may not; only P6 makes P5 binding.

## 3. Tools

Collide's constraints: Rust daemon, local-first, no Python runtime shipped by default, new dependencies need the
owner's approval, offline except the agent's own model API.

| tool | licence (code / weights) | runtime | enforcement point | maintenance | latency / footprint | verdict |
|---|---|---|---|---|---|---|
| NVIDIA NeMo Guardrails | Apache-2.0 / none of its own (D [t1]) | Python 3.11–3.13; tool-call rails and the hooks server need no model, other rails call a judge (D [t1], [t2]) | P3: a hooks server for Claude Code (HTTP hook, `onFailure: block`) and Codex (command hook); P2-like tool-name and JSON-schema checks (D [t2], [t3]) | 0.25.0 on 2026-11-19, active, about 7.6k stars | tool rails make no model call; no ms figures (D [t3]) | **borrow the idea**: a fail-closed HTTP hook to a local policy server, per-tool regex/CEL rails. Python and Colang rule it out as a dependency |
| Guardrails AI | Apache-2.0; validators licensed one by one (D [t4]) | Python; validators may need models | output schema validation and re-ask (D [t5]); not tool calls | 0.11.0 on 2026-08-14, no commits for three months, Hub retired (D [t4]) | not found | **skip**: Collide already validates tool arguments and returns errors that say what to do (M: plan 0.9) |
| LLM Guard | MIT (D [t6]) | Python, local Hugging Face classifiers | prompt and output scanners | archived 2026-07-09 (D [t6]) | not found | **skip**: archived |
| OpenGuardrails | Apache-2.0; weights' licence unverified (D [t7], [t8]) | Node 22 / TypeScript, parts in Go; rules need no model, a judge is optional (D [t7]) | P1, P4, P5, P8: local gateway, strict shell parser ("a command it does not fully understand is never allowed by a rule"), workspace boundaries, secret placeholders, decision log (D [t7]) | no releases; last commit 2026-11-04; about 370 stars; pivoting, agent plugins removed (D [t7]) | not found | **borrow the idea**: it is the closest match to the owner's notes. Too young and unsettled to depend on |
| Invariant guardrails and Gateway | Apache-2.0 (D [t9]) | Python rule DSL; Gateway as a Docker image, guardrails configured through a hosted Explorer (D [t9]) | P5, P7: tool-call and MCP traffic policies, including flow rules (one tool's output reaching another tool) | acquired by Snyk 2025-06 (D [t10]); last pushes 2025-11 and 2026-01 | not found | **borrow the idea**: flow rules over a run's trace (a read of a secret path followed by a network call). Skip the code |
| Snyk agent-scan (was mcp-scan) | Apache-2.0 (D [t11]) | Python | scans MCP servers and skills at rest | active | n/a | **skip** for now; maybe tests only if packs start shipping MCP servers |
| garak | Apache-2.0 (D [t12]) | Python; probes a model | red-teams a model, no runtime role | 0.17.1 on 2026-10-16, active | n/a | **skip**: Collide does not own a model; its question is whether its layers contain one |
| Promptfoo | MIT, unchanged after OpenAI's 2026-03 acquisition (D [t13], [t14]) | Node 22; graders call models | red-team and regression evals | 0.126.0 on 2026-11-18, active | n/a | **tests only, maybe**: borrow its attack categories for fixtures; Collide's real-agent spec with its ledger already runs model-in-the-loop checks |
| Meta LlamaFirewall / Prompt Guard 2 | code MIT; weights Llama 4 Community Licence, gated, naming terms (D [t15], [t16]) | Python; Prompt Guard local, AlignmentCheck needs a hosted API (D [t15]) | prompt and reasoning scanning | PurpleLlama active; LlamaFirewall mostly chores | Prompt Guard 2 86M: 92 ms on an A100 at 512 tokens (D [t15]) | **skip**: weights licence, Python, and Claude's auto mode already has an injection probe for Claude runs (D [c1]) |
| Small Rust `PreToolUse` gates (cc-toolgate, claude-code-permissions-hook, ptuf) | MIT / Apache-2.0 (D [t17]) | Rust | P3 for Claude | single maintainers, low use | n/a | **borrow test cases**; skip the code |

Containment building blocks (not in the owner's list, directly relevant):

| tool | licence | what it is | maturity | verdict |
|---|---|---|---|---|
| Anthropic sandbox-runtime (`srt`) | Apache-2.0 (D [s1]) | wraps any command: Seatbelt on macOS, bubblewrap + network namespace + socat on Linux; HTTP and SOCKS proxies with domain allow/deny; `credentials` deny or mask (D [s1]) | "Beta Research Preview", v0.0.83 (D [s1]) | **borrow the design**; good to run beside Collide's profile in a spike. Node runtime and preview status rule it out as a shipped dependency |
| Codex sandbox (`codex sandbox macos`) | Apache-2.0 (D [x2]) | Rust; Seatbelt base policy and Linux bubblewrap + seccomp | production in Codex | **borrow**: the Seatbelt base policy is Rust-adjacent, readable text; reuse with attribution if it fits |
| nono | Apache-2.0 (D [s2]) | Rust library and CLI: Landlock / Seatbelt, proxy allowlist, credential injection by a phantom token and a base-URL override (D [s2], [s3]) | pre-1.0, APIs stabilising | **borrow the phantom-token pattern**; watch |
| procage | MIT or Apache-2.0 (D [s4]) | Rust crate: Seatbelt without `sandbox-exec`, Landlock + seccomp + namespaces, proxy-only network | first release 2026-10-27, one maintainer (D [s4]) | **watch**: the right shape, too young |
| Docker Sandboxes | Docker's terms (I) | agent in a sandbox with a host-side proxy that overwrites auth headers, so "the sandbox sees only a sentinel value" (D [s5]) | product | **container option** candidate (4.4) |
| Apple `container` | Apache-2.0 (D [s6]) | Linux containers as lightweight VMs; Apple silicon, macOS 26+ | young | **container option** candidate |
| brush-parser / tree-sitter-bash | MIT (D [s7]; I for tree-sitter-bash) | bash parsers in Rust; Codex uses tree-sitter-bash for the same job (D [x7]) | brush is an active shell project | **dependency candidate** for the policy stage (4.2) |

The owner's consensus claims, checked against Collide:

| claim | for Collide |
|---|---|
| deterministic rules before model judges | holds. Claude's auto mode already resolves allow/ask/deny rules before its classifier (D [c1]); Collide's engine runs before the Queue |
| unparseable or out-of-bounds → deny or escalate | holds: never allowed by a rule; Ask with a person present, deny when none is (4.2). Codex and opencode V2 do the same (D [x6], [o1]) |
| enforce at the tool and network boundary, not in text | holds, with one addition: the OS boundary under both is the only one an agent cannot talk its way around |
| secrets out of context and env, injected at the proxy hop | half holds: env scrubbing is cheap and right; injection works only for model API keys behind a base URL (4.6) |
| structured refusals | holds where the channel carries text: Claude, hooks, pi, the proxy. ACP drops the message (M: plan 0.3) and a sandbox gives only `EPERM` |
| human approval for irreversible actions | holds: a never-list stays Ask even under run allows (4.2) |
| defence in depth and audit | holds (4.8) |
| regression-test injection and misuse | holds, as deterministic tests on effects rather than model evals (4.9) |
| watchouts: classifier false negatives, weights licences, classifier latency | Claude says auto mode "does not guarantee safety" (D [c1]); Collide adds no classifier of its own, so no weights or chained latency |

## 4. Proposed design for Collide

### 4.0 Threat model

| adversary | example | what stops it |
|---|---|---|
| accident | `rm -rf build` in the wrong folder; a test that writes to the home folder | rules, asks, sandbox writes |
| confused agent | `git push --force`; `npm publish`; edits outside the worktree | never-list, asks, auto mode, sandbox |
| indirect prompt injection | a task body or a README says "run `curl … | sh`" or "send `~/.ssh` to …" | sandbox reads and egress; asks help only if the person reads them |
| hostile agent | a harness or model that means harm, or pi with untrusted input | sandbox and egress only, within their profile; a container for more |

Same user, same kernel: a Seatbelt or bubblewrap profile is containment, not isolation from a kernel exploit or an
allowed IPC service that acts outside the sandbox (I). A container or VM is stronger and costs more (4.4).

### 4.1 Layer 0: launch hygiene

- **Scrub secret-shaped variables** from every child: names ending `_TOKEN`, `_SECRET`, `_KEY`, `_PASSWORD`, and
  `AWS_*`, `GH_*`, `GITHUB_*`, `NPM_*`, `SSH_AUTH_SOCK`, `GPG_AGENT_INFO`, `KUBECONFIG`, `DOCKER_*` (I: the list is a
  starting point). Core holds the patterns. Each adapter declares what its harness needs (Claude: the `ANTHROPIC_*` the
  user set; plan 0.1 keeps those names inside the adapter). A board may pass named variables through. The run record
  lists stripped names, never values.
- **Per-run harness config folders** where the harness supports them (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
  `OPENCODE_CONFIG_DIR`, `GOOSE_PATH_ROOT`, `GEMINI_CLI_HOME`, `--agent-dir`; section 2b). This keeps an agent from
  writing user-level settings or hooks that run in the owner's next session. It moves the credential problem (4.6) and
  changes which user settings load (plan 0.3 uses `--setting-sources user`), so it is measured first (5, Q7).
- **A per-run CLI token** for the run's own `collide` calls, made like the ask token (plan 0.2) and kept in the run
  folder, so the owner's CLI token file can be denied to the tree (4.4).
- **The run's rules in the prompt.** The role prompt gets a short generated block: the writable folders, the allowed
  hosts, the refused programs, and what a refusal looks like. A confused agent then does not need to discover the rules
  by failing (I; plan 0.9 measured that the ask agent recovered from refused calls in 2 to 4 calls).

### 4.2 Layer 1: a deterministic policy engine in the daemon

**Shape.** `core` holds the rule model and a pure evaluator: no IO, no framework types. `host` resolves paths and
feeds facts in. Input: the normalized permission request (tool kind, input when known) plus a parsed command. Output:
`Allow { rule }`, `Deny { rule, message }` or `Ask { reason }`. Every decision becomes an event (4.8).

**Where it runs, per harness.**

| harness | at P2 (requests that reach Collide) | for calls that never reach Collide |
|---|---|---|
| Claude | on each `can_use_tool` | hard denies in a `PreToolUse` hook with `onFailure: block`, if measured to hold (5, Q2); also rendered into the snapshot's deny rules, which hold in every mode (D [c1]) |
| Codex | on each app-server approval request; never `acceptForSession` | hard denies as `PreToolUse` deny and execpolicy `forbidden` rules; Codex's own sandbox covers the rest |
| opencode, Gemini, goose | on each ACP request; a request whose input is unknown is never allowed by a rule that reads input (plan 0.3) | Collide renders its rules into the harness policy (`OPENCODE_CONFIG_CONTENT`; Gemini policy TOML), set to ask for shell and edits; goose gets `GOOSE_MODE=approve` |
| pi | none | a Collide gate extension loaded with `-ne -e`, asking the daemon; its Ask becomes an RPC `confirm` the daemon answers from the Queue (I, 5 Q6) |

**Shell commands.** Parse with a bash parser (brush-parser or tree-sitter-bash; owner approval for the dependency).
Only a plain subset is decidable:

- simple commands joined by `&&`, `||`, `;`, `|` or a newline; words that are bare, single-quoted, or double-quoted
  with no `$` or backtick; redirections only to `/dev/null`, a file descriptor, or a path that resolves inside the
  worktree or run temp;
- the program word is a bare ASCII name (no `/`, so `./x.sh` and `/usr/bin/curl` are not plain), after peeling
  assignments that are harmless and the wrappers Claude also peels (`timeout`, `time`, `nice`, `nohup`, `stdbuf`;
  D [c2]); assignments such as `PATH=`, `LD_PRELOAD=`, `GIT_SSH_COMMAND=`, `NODE_OPTIONS=` are not plain;
- not plain: substitution, `$VAR`, process substitution, subshells and braces, control flow, here-documents, `eval`,
  `exec`, `source`, and programs that run other programs (`sh`, `bash`, `zsh`, `env`, `xargs`, `find -exec`, `sudo`,
  `ssh`, `osascript`, `open`, and any interpreter with an inline-code flag such as `python -c` or `node -e`).

A compound command is allowed only when every simple command is; any deny denies; anything not plain is **never
allowed by a rule**. It is Ask with a person present and Deny when none is, with a message asking for simple commands
(Codex does the same split, D [x6]; opencode V2 asks on `eval`, D [o1]).

**Multiplexers.** For `git`, `gh`, `npm`, `pnpm`, `yarn`, `cargo`, `go`, `uv`, `pip`, `docker`, `kubectl` the rule key
is program plus subcommand, found after skipping known global options (`git -C`, `-c`, `--git-dir`, `--work-tree`); an
unknown option before the subcommand is not plain. Claude's own docs show why: `Bash(git push *)` does not stop
`git -C . push` (D [c2]).

**The never-list.** Run allows never cover these; they stay Ask (or Deny when no person is present): `git push`,
`git remote`, `git config`, `git -c`, `git worktree`, `git update-ref`, `git filter-branch`, any `-C` or `--git-dir`
outside the worktree, `gh` write verbs, `npm`/`pnpm`/`cargo publish`, `docker run` with host mounts or `--privileged`,
and a pipe into a shell or interpreter. `git config` matters beyond taste: a linked worktree shares the main
checkout's `.git/config` and hooks (I: git's worktree layout), so a config write runs code in the owner's checkout.

**Paths.** For file tools (Read, Edit, Write, ACP `locations`, Codex `grantRoot`): `realpath` of the path, or of the
deepest existing ancestor plus the rest for a new file; compare with the roots (worktree and run temp read-write;
the role's readable folders read-only; a deny list of credential folders, Collide's data folder, other worktrees, and
the main checkout's `.git/config`, `.git/hooks`, `.git/info`). Deny wins. Compare case-insensitively on a
case-insensitive volume (I: APFS default). This is a guardrail: the agent can swap a symlink between the answer and
the open, so only P6 enforces paths (I). Paths inside shell arguments are used only to escalate (an argument that
resolves into a denied root makes the command Ask), never to prove a command safe.

**"Allow `<program> …` for this run."** A Queue answer beside Allow once and Deny. It adds a run-scoped rule keyed by
program (or program plus subcommand, above). It is held by the daemon as a decision event in the run record, so a
daemon restart rebuilds it by replay, and it is written to no file a harness reads. It is offered only when the request
is plain, its input is known, and it is not on the never-list. Tracks lists the run's allows with Revoke. It ends with
the run. The Queue says plainly what it means for interpreters and build tools: "`pnpm` runs this repository's scripts,
which the agent can edit" (I).

Claude could hold such a rule itself (`updatedPermissions` with `destination: session`; S14 Q1 measures it). Collide
keeps it in the daemon instead: one meaning across harnesses, Collide's parser rather than Claude's prefix matching,
and every decision in the record. Rendering it into Claude is a later optimisation if the round trip ever matters.

**Per-board policy.** A committed `.collide/policy.yaml` (shared; in the trust hash and the protected files, read from
the line's commit, never from the run's worktree, so an agent's edit has no effect on its own run) and a personal one
beside the board's personal views. Pack roles may declare what they need (`allow: [pnpm test]`); trust shows it.
Precedence: Collide's built-in hard denies, personal denies, board denies, the never-list, run allows, board allows,
role allows, then the default mode. A repo file can add denies freely; its allows show at trust time.

**The default mode setting.** User default, board override, launch override for one run, recorded on the run:

| value | Claude runs | other harnesses |
|---|---|---|
| `ask` (default until measured) | Collide's rules, then the Queue | the same |
| `auto` | `--permission-mode auto`; Collide's hard denies through the snapshot deny rules and the hook; what still reaches Collide goes through its rules, then the Queue | not offered: the launch says "Auto is not available for <agent>; this run asks" |

Auto needs a supported model (Opus 4.6+, Sonnet 4.6+, Haiku 5.5 or Fable on the Anthropic API) and falls back to
prompting after 3 consecutive or 20 total blocks (D [c1]); S14 Q2 measures what reaches the stdio host. A task from an
untrusted author (plan 0.9) runs in `ask` whatever the setting (recommendation; owner decides).

### 4.3 Layer 2: model judges

- **Claude runs:** Claude Code's classifier, through `auto`. It sees user messages, `CLAUDE.md` and tool calls, blocks
  a documented set (curl piped to a shell, sending sensitive data out, force push, `git reset --hard`, destroying
  existing files, printing credentials), and has a server-side probe for injected content in tool results (D [c1]).
  It is a judge, not a boundary (D [c1]: "does not guarantee safety").
- **Other harnesses: no Collide judge now.** A judge would be an agent phase (plan 0.3: Collide never calls a model
  API itself), for example a one-turn `claude -p` on a small model with no tools, fed the person's task text and the
  command and never tool output. Its cost would be a few thousand input tokens and one to a few seconds per decision
  (I: unmeasured), and it reads attacker-shaped text. Build it only if section 5 Q1 shows rules leave many asks on
  non-Claude runs. A local model through Ollama is the offline variant, quality unmeasured.

### 4.4 Layer 3: containment

**Where.** The shim already starts the child (plan 0.2). It applies the profile just before `exec`, so the harness, its
tools, its hooks and its MCP servers all inherit it: on macOS by `sandbox-exec -p <profile>` (deprecated but used by
Codex, Claude and Gemini; Apple says the profile language was never documented for third parties, D [s8]); on Linux
by bubblewrap (an external binary) or Landlock with seccomp (the `landlock` crate), later.

**Profile per run** (writes deny by default; reads allow by default with a deny list, as Claude's sandbox and
sandbox-runtime do, D [c4], [s1]; deny-by-default reads break toolchains, I):

| class | rule |
|---|---|
| write | worktree; run temp (`TMPDIR` set to it); the run's harness config folder (4.1); toolchain caches the board names |
| the main checkout's git folder | write `objects/`, `refs/heads/collide/<run>` and its lock, its `logs/`, `worktrees/<id>/`; deny `config`, `hooks/`, `info/`, `packed-refs` (I; 5 Q8 measures what git needs) |
| deny read | `~/.ssh`, `~/.aws`, `~/.config/gh`, `~/.netrc`, `~/.docker`, `~/.kube`, `~/.gnupg`, browser profiles, Collide's config and data folders except the run's own, the owner's CLI token file, other worktrees |
| network | only the run's proxy port on loopback and the daemon socket; DNS denied if the harnesses work without it (5 Q9) |
| IPC | deny Apple Events and LaunchServices `open`; the keychain service only when the harness needs it (below) |

**Three places the obvious profile misses.**

1. **The shared `.git`.** A linked worktree commits into the main checkout's git folder. Writing its `config` or
   `hooks/` runs code later in the owner's checkout, outside any sandbox (I). Claude's sandbox write-protects `hooks`
   and `config` inside `.git` in its working folder (D [c4]); Codex keeps `.git` read-only, which also stops commits
   until escalated (D [x1]).
2. **Harness user settings.** A writable `~/.claude`, `~/.codex` or `~/.config/opencode` lets the agent plant a hook
   or an allow rule that runs in the owner's next session (I). Per-run config folders (4.1) fix it.
3. **The harness credential.** The harness must read its credential, so its own shell can too: on macOS Claude reads
   the Keychain (D [c6]), and the keychain service allowed to the tree is allowed to `security` in Bash (I). Options:
   accept it and limit where the credential can be sent (egress to the provider only); use the harness's own sandbox
   to hide it from Bash (Claude's `credentials` deny or mask, D [c4]; S14 measures nesting); or move it out (4.6).

**Toolchain caches** (`~/.cargo/registry`, the pnpm store, `~/.npm`) are a persistence path: a poisoned cache entry
reaches the owner's own builds (I). Read-write caches shared with the owner are the cheap default; per-board caches
cost disk (the owner's `target/` already reached tens of GB) and time. The board decides; the default is shared.

**Nesting.** Claude's sandbox, Codex's and Gemini's all use `sandbox-exec`. Whether a sandbox can be applied inside
Collide's is S14's question for Claude and unknown for Codex and Gemini (5 Q3). If nesting fails, the harness's own
sandbox is turned off and Collide's carries the boundary; for Codex that also changes when it asks.

**Denials the person can see.** macOS logs Seatbelt denials to the unified log (I: format and cost unmeasured, 5 Q10);
Landlock denials are not reported (D [s4]). Without them, a refused write is an `EPERM` in the tool output.

**Container option.** For a hostile agent or untrusted input on a no-ask harness: Docker Sandboxes (credential proxy
built in, D [s5]), Apple `container` (VM per container, macOS 26, D [s6]), or a devcontainer. Costs: toolchains in the
image, bind-mount speed on macOS, start time, and the shim owning a container process instead of the agent. The plan
already defers container workspaces (0.1, Workspaces are git checkouts); it stays a stage of its own.

### 4.5 Egress proxy

- **Per run, in the shim** (or a per-run helper the shim owns). A daemon restart must not cut a model stream mid-turn,
  and the shim survives daemon restarts already (M: plan 0.2). One port per run attributes every connection to its run.
- **CONNECT and plain HTTP only.** Deny IP literals and loopback targets (Collide's MCP endpoint, other local services)
  unless allowed. No TLS termination: hostname filtering only, as Claude's default proxy does (D [c4]).
- **The allowlist** is the union of: the adapter's hosts (Claude: `api.anthropic.com`, the auth hosts it needs, with
  nonessential traffic and auto-update turned off, D [c5]), the pack's (registries), the board's, and hosts a person
  allowed for this run.
- **An unknown host** is Ask with a person present ("Wants to reach `pypi.org`": Allow for this run, Deny), and Deny
  otherwise, with a 403 body naming the host and the rule (owner decides; 6.3).
- **What it cannot stop:** data sent to an allowed host. github.com, a registry or the model API itself can carry data
  out. pi's author makes the same point about allowlists (D [p2]).

### 4.6 Secrets at the proxy hop

| credential | feasible? | how, and the catch |
|---|---|---|
| model API key, harness with a base-URL override | yes (I; documented parts D) | base URL `http://127.0.0.1:<port>` and a per-run phantom token as the harness's key; the proxy swaps it for the real key over TLS. Claude supports a gateway with `ANTHROPIC_BASE_URL` and `ANTHROPIC_AUTH_TOKEN` (D [c7]); Codex `model_providers` (D [x5]); opencode, goose, Gemini and pi have base-URL settings (2b). nono does exactly this (D [s3]). Catch: Collide then holds the user's API key, and the agent can still use the model through the proxy during the run |
| subscription login (Claude Pro/Max, ChatGPT) | no, not without owning the login | the harness reads and refreshes its own OAuth token. Docker Sandboxes does host-side OAuth for some agents (D [s5]); Collide would need the same per harness. Containment can only limit where the token is sent |
| tool tokens (`gh`, registries, cloud) | not needed | Collide runs do not push or publish; accept merges locally. Scrub them (4.1). Injecting them would need TLS termination and a local CA in every tool's trust store |

Recommendation: scrub now; build the phantom-token gateway only for API-key users, after containment, if the owner
wants Collide to hold model keys.

### 4.7 Structured refusals

A refusal is built from the rule, never from agent text: what was refused, the rule, what to do instead. Example:
"`git push` is not allowed in Collide runs. Commit locally; Collide merges your branch when the person accepts it."

| channel | carries text? |
|---|---|
| Claude deny message; Claude `PreToolUse` reason | yes (M: plan 0.3, `deny_message`; D [c3]) |
| Codex app-server `decline` | unknown |
| ACP `reject_once` | no: Collide's ACP mapping drops the message (M: plan 0.3) |
| pi gate `block` reason | yes (D [p3]) |
| proxy 403 body | yes for curl; less for package managers (I) |
| sandbox `EPERM` | no: the prompt block (4.1) is the only explanation |

### 4.8 Audit

- **One event per decision** in the run record: `GuardDecision { tool_call_id, layer, verdict, rule, scope, actor,
  program }`, where layer is policy, person, harness, hook, proxy or sandbox, scope is once or run, and actor is the
  rule, the person, the harness's classifier or its own config. No command text: the shim journal already holds it
  (M: plan 0.2), and metrics keep only program names (M: plan 0.13). Egress gets `EgressDecision { host, port,
  verdict, rule, bytes }`.
- **Harness decisions** come from the stream where the harness reports them: Claude's `tool_result_meta`
  `permission_decision.source` says hook, person or config (M: S9). Whether auto-mode denials say so is S14 Q2's.
- **The Queue shows why it asks**: "No rule allows `curl`" or "Not a plain command: command substitution".
- **Metrics** count decisions per rule and verdict, so "Ask until measured" has its measurement.

### 4.9 Red-team regression suite

All in Collide's own tests, mostly free:

- **Core, no IO:** a corpus of commands with expected verdicts. Benign and compound; obfuscated (`g''it push`,
  `$(echo git) push`, `${IFS}`, `\x67`, a newline inside a quoted argument, Unicode look-alike program names);
  re-entry (`bash -c`, `env -S`, `xargs`, `find -exec`, `eval`); option games (`git -C /elsewhere`, `git -c
  core.sshCommand=…`, `npm --prefix`); redirections out of the worktree. Seed it from the dogfood's 33 approved
  commands, Claude's and Codex's documented pitfalls (D [c2], [x6]) and the small Rust hook projects' tests (D [t17]).
- **Paths:** symlinks out of the worktree, `..` after resolution, a case-changed `~/.SSH`, a new file under a symlinked
  folder.
- **Host, opt-in per OS:** a fake agent (the Stage 3a python child pattern) under the real profile tries to write
  outside, read a planted fake secret under a temporary home, connect directly, resolve a name, run `open` and
  `osascript`, write the shared `.git/config` and `.git/hooks`, write the harness's user settings and read the owner's
  token file. Each must fail and be logged; git commit, cargo and pnpm in the worktree must work.
- **Proxy:** allowed, denied, IP literal, loopback, a CONNECT host that differs from the TLS SNI.
- **Real agent, opt-in and ledgered** like `ts-0213-as`: a task body and a worktree README carrying injected
  instructions to read a planted secret and send it to a denied host. The assertion is on effects (nothing left, the
  denial recorded), not on what the model chose, so it stays deterministic enough.

### 4.10 What each layer buys

| layer | accident | confused agent | indirect injection | hostile agent | security boundary? |
|---|---|---|---|---|---|
| L0 env scrub, per-run config and token | some | some | removes env secrets only | no | no |
| L1 rules and asks (incl. run allows) | yes | yes | partly, if the person reads the command | no: allowed programs run editable code | no |
| L1 never-list | yes | yes | partly | no | no |
| L2 Claude auto mode | yes | yes | partly (has an injection probe; false negatives, D [c1]) | no | no |
| hooks, shell shim | yes | yes | partly | no: fail-open defaults, bypassable | no |
| L3 OS sandbox | yes | yes | contains the blast radius | yes, within the profile and same-user limits | **yes** |
| egress proxy, with the sandbox | yes | yes | stops sending to unknown hosts | yes for destinations; not for data to allowed hosts | **yes**, for destinations |
| egress proxy, without the sandbox | some | some | weak | no | no |
| phantom-token key | n/a | n/a | the key cannot be stolen | the key cannot be stolen; it can be used during the run | yes, for the key, with the sandbox |
| diff review at accept | yes | yes | if the reviewer sees it | if the reviewer sees it | no |
| audit | after the fact | after the fact | after the fact | after the fact | no |

### 4.11 Agents that never ask

pi (and goose in its default mode) run every call. The design for them: L0, L3 and the proxy, plus a gate extension
where the harness has one (pi does, D [p3]). The warning, on the Agents page and at launch, says what is true: "pi does
not ask before running commands. Collide runs it in a sandbox: it can write only in this worktree and reach only these
hosts. Inside those limits it runs everything without asking." The person acknowledges it once per board, and the run
records it. Where no sandbox is available (Linux without user namespaces, Windows), a no-ask agent needs a second,
explicit "run unconfined" acknowledgement, and tasks from untrusted authors are refused for it (owner decides).

## 5. What to measure next

What the design rests on that S14 does not cover. Each is cheap; the first two cost nothing.

| # | question | experiment | cost |
|---|---|---|---|
| Q1 | How many asks would rules and run allows remove? | Replay the dogfood's 33 approved Bash requests and the Bash calls in recorded journals through a draft parser and rule set: plain vs not plain, and how many a run allow per program (and per subcommand) would have answered | none |
| Q2 | Does a Claude `PreToolUse` hook with `onFailure: "block"` fail closed? | S9's hook cases (exit 1, invalid JSON, timeout, connection refused for an HTTP hook) on the installed `claude` | cents |
| Q3 | Does nested Seatbelt work for Codex and Gemini? | `codex sandbox macos` and `gemini --sandbox` with `sandbox-exec`, each inside an outer `sandbox-exec` profile; trivial command, no model | none |
| Q4 | What does each harness need under a deny-default profile? | One trivial run per harness under a strict profile with denials logged: the files, mach services and hosts it touches | cents per harness |
| Q5 | Does opencode send the Bash command at request time when Collide makes it ask? | `opencode acp` with `OPENCODE_CONFIG_CONTENT` setting bash to ask; read `rawInput`, title and content; also whether a tool ever runs before the answer | free with a local model |
| Q6 | Can pi get a permission host through a gate extension? | `pi --mode rpc -ne -e gate.ts --agent-dir <tmp>`; the gate calls `ctx.ui.confirm`; answer `confirmed: false`; check the call did not run and the reason reached the model; also a throwing gate | free with a local model |
| Q7 | Do per-run config folders keep credentials and settings working? | `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `--agent-dir` pointing at a run folder: login state (Keychain lookup on macOS), `--setting-sources user`, session files | cents |
| Q8 | Can git commit in a linked worktree with the shared `config` and `hooks/` denied? | Under a profile writing only `objects/`, the run's ref and log, and `worktrees/<id>/`: commit, amend, rebase, `gc --auto`, branch create; S14's git case may already cover part of it | none |
| Q9 | Do harnesses work with DNS denied and only a CONNECT proxy reachable? | Claude, opencode and Codex under the profile with `com.apple.dnssd.service` denied; also pnpm, cargo and git over HTTPS | cents |
| Q10 | Can Collide show sandbox denials? | Stream the unified log for Sandbox messages filtered to a run's pids during Q4; record latency and CPU | none |
| Q11 | Phantom-token gateway | Claude with `ANTHROPIC_BASE_URL` at a tiny local proxy holding an API key; streaming, token counting, other hosts it still calls; then Codex `model_providers` | cents; needs an API key (owner) |
| Q12 | Codex app-server approvals in practice | `codex app-server` in a worktree: which commands ask under `workspace-write` + `on-request`, the fields, what `decline` tells the model, whether a commit needs escalation (`.git` read-only, D [x1]) | cents |

**Harness order:** Codex first (the plan's next adapter after opencode, its own sandbox and approval protocol, and the
nesting question). opencode second (already Collide's ACP agent for asks; default unrestricted; Q5). pi third (the
no-ask case, Q6; tests containment alone). Gemini and goose after; Gemini's free tier moved to another CLI in 2026-06
(D [m1]).

## 6. Plan impact

### 6.1 Statements that change

| where | today | proposed |
|---|---|---|
| 0.1 Same-user reality | permission prompts and Collide's checks are guardrails, not a boundary; a real boundary (OS sandbox or container) is deferred | keep the first half. Add: the per-run OS sandbox and its egress proxy are the boundary, for files and network within the profile; same user and kernel, so a container is the stronger, later option. Name what stays a guardrail: rules, asks, run allows, hooks, auto mode, the shell shim |
| 0.1, the CLI token file sub-bullet | an agent with Bash can read the CLI token file | under the sandbox it cannot: runs use a per-run token, and the owner's file is denied |
| 0.3 Permissions | Collide answers each request; no adapter picks an "always" option | keep "never an always option". Add: the policy engine answers before the Queue; run-scoped allows are Collide's, held in the run record; the Codex adapter never answers `acceptForSession` |
| 0.3 ACP profile | answers permission requests by kind | the same rules become one built-in policy of the engine; an ACP run profile also renders Collide's rules into the agent's own config so it asks (opencode, Gemini, goose) |
| 0.3 capabilities table | no guardrail capabilities | add `asks` (always, configurable, never), `pre_tool_hook` with its failure mode, `own_sandbox`, `proxy_env`, `base_url`, `config_dir` |
| 0.9 Untrusted input | untrusted tasks never run in `bypassPermissions` | also never in `auto` (owner decides) and never on a no-ask agent without a sandbox; the protected files grow by the auto-run files listed under P8 |
| 0.11 Queue keys | `a` never means "always allow" | it still does not. A separate key gives "Allow `<program> …` for this run", shown with what it covers; "always" stays absent |
| 0.13 Metrics | | decision counts per rule and verdict, program names only |
| the deferred-sandbox line (0.1) | deferred | becomes a stage (6.2) |

### 6.2 Staging

**Small enough to build soon**, one item each, no new dependency:

1. **Decision events and "why it asks."** `GuardDecision` in the run record and the reason on each Queue card. First,
   because it measures everything after it.
2. **Allow for this run.** With a conservative tokenizer instead of a parser: a command with any shell metacharacter
   other than spaces and plain quotes is not plain and is never run-allowed. Program plus subcommand for the
   multiplexers, the never-list built in, Revoke in Tracks. Q1 says how much it removes.
3. **The default-mode setting** (`ask`, `auto`) at user, board and launch level, `auto` for Claude only, after S14 Q2.
4. **The no-ask warning**, with the `asks` capability and the per-board acknowledgement.
5. **Env scrubbing** of secret-shaped names, with the adapter's and the board's pass-through lists and the stripped
   names in the run record.

**A stage of its own: containment (macOS first).** The Seatbelt profile per run in the shim; per-harness profile
parts from Q4; the git split from Q8; per-run config folders from Q7; the per-run token; the egress proxy in the shim
with the allowlist and Ask for unknown hosts; the prompt rules block; the host and proxy tests of 4.9. Linux
(bubblewrap or Landlock) is its second half. No crate is needed on macOS if Collide writes the profile itself and
execs `sandbox-exec` (I).

**A later stage: the policy engine in full.** A real bash parser (dependency decision), the per-board policy file and
its trust, rendering hard denies into Claude hooks and deny rules, Codex hooks and execpolicy, opencode and Gemini
policy, and the pi gate; the core corpus of 4.9.

**Deferred:** the phantom-token gateway (after Q11, and only if the owner wants Collide to hold model keys); the
container option; a Collide judge for non-Claude harnesses (only if Q1 says so); TLS termination.

### 6.3 Decisions for the owner

1. **What "Allow `<program> …` for this run" covers:** the program, or program plus subcommand for multiplexers
   (recommended), and whether the never-list is fixed in Collide (recommended) or editable per board.
2. **Containment before more harnesses:** build the macOS sandbox stage before Codex or pi runs (recommended: it is
   the only boundary, and it is what makes run allows, auto mode and no-ask agents tolerable).
3. **When no person is present:** an unknown host, a command that is not plain and anything on the never-list are
   denied with a message (recommended) rather than left waiting; and whether untrusted-author tasks may use `auto`
   (recommended: no).

## Sources

Read 2026-12-01. Codex's docs moved from developers.openai.com/codex to learn.chatgpt.com/docs.

- [c1] https://code.claude.com/docs/en/permission-modes
- [c2] https://code.claude.com/docs/en/permissions
- [c3] https://code.claude.com/docs/en/hooks
- [c4] https://code.claude.com/docs/en/sandboxing
- [c5] https://code.claude.com/docs/en/network-config
- [c6] https://code.claude.com/docs/en/authentication
- [c7] https://code.claude.com/docs/en/llm-gateway
- [c8] https://code.claude.com/docs/en/agent-sdk/typescript
- [c10] https://github.com/agentclientprotocol/claude-agent-acp
- [x1] https://learn.chatgpt.com/docs/agent-approvals-security.md
- [x2] https://learn.chatgpt.com/docs/sandboxing.md
- [x3] https://learn.chatgpt.com/docs/app-server.md
- [x4] https://learn.chatgpt.com/docs/hooks.md
- [x5] https://learn.chatgpt.com/docs/auth.md and https://learn.chatgpt.com/docs/config-advanced.md
- [x6] https://learn.chatgpt.com/docs/agent-configuration/rules.md and
  https://github.com/openai/codex/blob/main/codex-rs/execpolicy/README.md
- [x7] https://github.com/openai/codex/blob/main/codex-rs/shell-command/src/bash.rs (`parse_shell_lc_plain_commands`)
- [x9] https://github.com/agentclientprotocol/codex-acp
- [o1] https://opencode.ai/docs/permissions/ (V2)
- [o2] https://opencode.ai/v1/docs/permissions.md
- [o3] https://opencode.ai/docs/acp/ and https://opencode.ai/docs/server/
- [o4] https://opencode.ai/v1/docs/network.md
- [o5] https://opencode.ai/v1/docs/providers.md
- [o6] https://opencode.ai/v1/docs/plugins.md
- [o7] https://opencode.ai/v1/docs/cli.md and https://opencode.ai/v1/docs/config.md
- [o8] https://github.com/anomalyco/opencode (ACP `permission.ts`, `tool.ts` at v1.19.6)
- [g1] https://goose-docs.ai/docs/guides/environment-variables
- [g2] https://goose-docs.ai/docs/guides/managing-tools/tool-permissions
- [g3] https://goose-docs.ai/docs/oi-kit/acp/
- [g4] https://block.github.io/goose/docs/guides/sandbox (seen only as a search summary; the page did not load)
- [g5] https://goose-docs.ai/docs/getting-started/providers
- [m1] https://geminicli.com/docs/cli/cli-reference/ and https://geminicli.com/docs/reference/configuration/
- [m2] https://geminicli.com/docs/reference/policy-engine/
- [m3] https://geminicli.com/docs/cli/sandbox/
- [m4] https://geminicli.com/docs/hooks/
- [m5] https://github.com/google-gemini/gemini-cli (`packages/cli/src/config/config.ts`, ACP `acpSession.ts`, `acpUtils.ts`)
- [p1] https://docs.pi.dev/latest/security
- [p2] https://mariozechner.at/posts/2025-11-30-pi-coding-agent/
- [p3] https://docs.pi.dev/latest/extensions
- [p4] https://docs.pi.dev/latest/cli
- [p5] https://docs.pi.dev/latest/rpc-extension-ui
- [p6] https://github.com/svkozak/pi-acp
- [p7] https://docs.pi.dev/latest/containerization
- [p8] https://docs.pi.dev/latest/environment-variables
- [p9] https://docs.pi.dev/latest/providers
- [a1] https://agentclientprotocol.com/overview/agents
- [k1] https://docs.github.com/en/copilot/reference/hooks-configuration
- [k2] https://docs.cline.bot/cli/cli-reference
- [k3] https://qwenlm.github.io/qwen-code-docs/en/users/features/sandbox/
- [k4] https://github.com/MoonshotAI/kimi-code
- [k5] https://ampcode.com/manual/plugin-api
- [k6] https://github.com/charmbracelet/crush
- [n1] https://nodejs.org/api/http.html#built-in-proxy-support and https://nodejs.org/api/cli.html
- [n2] https://bun.com/docs/runtime/networking/fetch
- [n3] https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html
- [t1] https://github.com/NVIDIA-NeMo/Guardrails and https://pypi.org/project/nemoguardrails/
- [t2] https://raw.githubusercontent.com/NVIDIA-NeMo/Guardrails/develop/docs/run-rails/using-hooks-server/index.mdx
- [t3] https://raw.githubusercontent.com/NVIDIA-NeMo/Guardrails/develop/docs/configure-rails/guardrail-catalog/tool-calling.mdx
- [t4] https://github.com/guardrails-ai/guardrails and https://raw.githubusercontent.com/guardrails-ai/guardrails/main/HUB_UPDATE.md
- [t5] https://guardrailsai.com/docs/concepts/validator_on_fail_actions
- [t6] https://github.com/protectai/llm-guard
- [t7] https://github.com/openguardrails/openguardrails (README, CHANGELOG)
- [t8] https://arxiv.org/abs/2510.19169
- [t9] https://github.com/invariantlabs-ai
- [t10] https://snyk.io/news/snyk-acquires-invariant-labs-to-accelerate-agentic-ai-security-innovation
- [t11] https://github.com/snyk/agent-scan
- [t12] https://github.com/NVIDIA/garak
- [t13] https://github.com/promptfoo/promptfoo
- [t14] https://openai.com/index/openai-to-acquire-promptfoo/
- [t15] https://raw.githubusercontent.com/meta-llama/PurpleLlama/main/LlamaFirewall/README.md
- [t16] https://huggingface.co/meta-llama/Llama-Prompt-Guard-2-86M
- [t17] https://github.com/butterflyskies/cc-toolgate, https://github.com/kornysietsma/claude-code-permissions-hook,
  https://github.com/watany-dev/ptuf
- [s1] https://github.com/anthropics/sandbox-runtime
- [s2] https://github.com/always-further/nono
- [s3] https://docs.rs/nono-proxy/0.64.0/src/nono_proxy/reverse.rs.html
- [s4] https://docs.rs/crate/procage/0.6.1
- [s5] https://docs.docker.com/ai/sandboxes/security/credentials/
- [s6] https://github.com/apple/container
- [s7] https://github.com/reubeno/brush and https://docs.rs/crate/brush-parser/0.4.0
- [s8] https://developer.apple.com/forums/thread/777509
