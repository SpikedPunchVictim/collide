---
id: ts-0247-vb
kind: task
status: done
title: "The scrub, git sign-in off and the run token"
owners: []
links:
  - { type: blocked-by, to: ts-0246-ft }
---

## Goal

What a run's agent child gets in its environment (0.2): a scrub of secret-shaped names, git's own sign-in turned
off, and a per-run token. The record of a run names the variables removed, never their values. The same scrub
function is what the commands of gates, provisioning and a workspace hook will use; here it is built and tested at
the `base_env` level, since those commands do not run in the daemon yet (a gap in the stage's text).

## Success criteria

- **The scrub's test.** A name is secret-shaped, case-insensitively, when it ends in `KEY`, `TOKEN`, `SECRET`,
  `PASSWORD`, `_PAT` or `CREDENTIALS`, begins with `AWS_`, `GH_`, `GITHUB_`, `NPM_` or `DOCKER_`, or is one of
  `DATABASE_URL`, `SSH_AUTH_SOCK`, `GPG_AGENT_INFO`, `KUBECONFIG` (0.2; open question 23 answered: strip
  `SSH_AUTH_SOCK`). It is a pure function in `core` with a table test.
- **Where it applies.** `BaseEnvironment::for_child` (`host/src/base_env.rs`) gains a scrubbing form that returns the
  child's environment and the sorted list of names it removed. It is applied to the agent child at the phase start in
  `host/src/file_run.rs` and for an ask agent in `host/src/ask_runner.rs`. It is not applied to the callers that
  need the person's credentials (the builder reads `daemon.rs` and `sources.rs` and names each caller it left
  alone, and why). The scrub runs on the captured base first; the layered env (a role's `env`, an agent entry's
  `secrets` resolved from the keychain) is added after, so an agent entry's `secrets` value still arrives.
- **Keep lists.** The adapter declares names to keep (`EnvStrip` in `core/src/adapter.rs`, or a sibling field):
  Claude keeps `ANTHROPIC_*`. A per-board keep list is in the user's file only and is refused in the repo's file
  (0.7, "Run guardrail keys"; the key name is an item decision). The registry has no list value type
  (`ValueType` in `core/src/settings_registry.rs`): this item adds a string-list type, with the
  registry's own tests.
- **The Claude child** also gets `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1`, which strips the agent's Bash of what `claude`
  keeps for itself. S15 P5 measured it removing `*_TOKEN`, `*_PASSWORD`, `*_KEY`, `DEPLOY_CREDS`, a `DATABASE_URL` with
  a
  password, `PGPASSWORD`, `AWS_ACCESS_KEY_ID` and `SSH_AUTH_SOCK`, and keeping `GITHUB_TOKEN`, `GH_TOKEN`,
  `AWS_PROFILE` and `npm_config_registry`: the first two go in Collide's scrub. `ANTHROPIC_API_KEY` under that
  scrub is `ts-0243-zv`'s result; this item does not say what the agent's Bash sees of it.
- **The record.** `RunRecordResult` (`core/src/owner/run.rs`) names the removed variables as a list of names, with no
  value, for the run's agent. With the eleven names of the criterion below, it names ten.
- **Git sign-in off.** The agent's environment sets `GIT_CONFIG_COUNT=1`, `GIT_CONFIG_KEY_0=credential.helper` and
  `GIT_CONFIG_VALUE_0=` (empty), which should override the person's helper (inferred; open question 33). A test with
  the real `git` binary, a temporary home whose `.gitconfig` names a helper script, and `git credential fill` finds
  that the script did not run.
- **The run token.** A per-run token is made as the ask's is (`ask_runner.rs`, the token in the ask folder's
  `mcp.json`) and written in the run's folder, readable by the owner only. The owner's CLI token file is on the
  read-deny list (`ts-0249-zx`); the run's own token folder is not.
- With `GITHUB_TOKEN`, `GH_TOKEN`, `AWS_PROFILE`, `MY_API_KEY`, `my_service_token`, `PGPASSWORD`, `DATABASE_URL`,
  `DEPLOY_PAT`, `npm_config__auth`, `SSH_AUTH_SOCK` and `ANTHROPIC_API_KEY` in the captured environment, a Claude
  run's agent gets only `ANTHROPIC_API_KEY` of the eleven, and the record names the other ten.
- A name on the per-board list is kept. An agent entry's `secrets` value still arrives. The environment function a
  gate would use loses the same names (tested at that function; no gate runs yet).
- The 0.7 load check. `core/src/settings.rs`'s `is_secret_name` matches only four suffixes today and
  the 0.7 `env` line check uses it. This item adds the wider test as a new function and leaves `is_secret_name`
  alone, so a role's literal `env` of `AWS_PROFILE` or `DOCKER_HOST` still loads (coordinator's decision, 2026-12-02:
  one test would refuse a role's literal `DOCKER_HOST`).

## Tests

Write these first:

- Core: the scrub's test, one case per suffix, prefix and exact name, upper and lower case, and names that must not
  match (`PATH`, `HOME`, `LANG`). A suffix is matched as the end of the name, as today's `is_secret_name` does, so a
  name such as `MONKEY` matches `KEY`; the builder tests the rule as the code has it and says so.
- Host, `host/tests/base_env.rs`: a seeded environment with the eleven names plus `PATH` and `HOME` comes out of the
  scrubbing form with only `ANTHROPIC_API_KEY`, `PATH` and `HOME`; the removed list is the other ten, sorted; the
  value of none is in the list.
- A name on the keep list, and an adapter's keep (`ANTHROPIC_*`), survive; an entry's `secrets` added after survive.
- Host, over fake Claude: a phase's child env (the fake records its env) has `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1`,
  the `GIT_CONFIG_*` triple, and none of the ten; the run record lists the ten.
- Host, real `git` only: the `credential fill` test above, in a temporary home, no network.
- Registry: the list type, if built, round-trips and is refused in the repo's file with the key named.
- The run token: the file exists in the run's folder with mode 0600 and is gone, or kept, as the ask's is at the end
  (the builder follows the ask's behaviour and says which).

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The scrub", "Git sign-in", "A run token" and the scrub criterion; 0.2
  (the base environment); 0.7 ("Secrets are names, not values"; "Run guardrail keys"); open questions 13, 15, 23, 33.
- Secrets reach an agent only as an agent entry's `secrets`, from the keychain (0.7). That path is unchanged.
- The per-board keep list is in the user's file and never in the repo's: a committed list would hand the person's
  secrets to agents (0.7).
- Provisioning in `host/src/workspace.rs` runs git only; the commands of gates and workspace hooks are
  `host/src/hooks.rs`'s `HookExecutor`, still a `todo!` for Stage 7 (tag `hooks: invocation`). When Stage 7 builds it,
  it calls this scrub. Say so in `hooks.rs`'s doc comment here.
- Area: `core` (test, registry, `EnvStrip`, run record), `host` (`base_env.rs`, `file_run.rs`, `ask_runner.rs`,
  `adapters/claude/{mod,launch}.rs`).

### Built

- The rule: `core/src/env_scrub.rs`, `is_secret_shaped(name)`, case-insensitive: ends in KEY, TOKEN, SECRET, PASSWORD,
  `_PAT` or CREDENTIALS; begins with AWS_, GH_, GITHUB_, NPM_ or DOCKER_; or is DATABASE_URL, SSH_AUTH_SOCK,
  GPG_AGENT_INFO or KUBECONFIG. A suffix is the end of the name, so `MONKEY` and `KEYBOARD`-style names behave as
  `is_secret_name` does (`MONKEY` matches, `KEYBOARD` does not); `core/tests/env_scrub.rs` holds both. `is_secret_name`
  in `core/src/settings.rs` is untouched.
- The scrubbing form: `BaseEnvironment::for_scrubbed_child(strip, keep, extra)` in `host/src/base_env.rs`, returning
  `ScrubbedEnv { env, removed }`. Order: the base minus the adapter's strip; the secret-shaped names that neither the
  adapter's keep nor the user's keep list names are removed; then `extra` (role `env`, the adapter's context
  variables, the entry's `secrets`, the run markers); `COLLIDE_RUNTIME` is dropped; the git triple
  (`GIT_SIGN_IN_OFF`: `GIT_CONFIG_COUNT=1`, `GIT_CONFIG_KEY_0=credential.helper`, `GIT_CONFIG_VALUE_0=`) is set last,
  so no layer turns git's sign-in back on. `removed` is sorted, names only, and does not list a name the adapter's strip
  took out (it is gone for another reason) or one `extra` put back.
- The adapter keep list lives in `EnvStrip` (`keep_names`, `keep_prefixes`, `core/src/adapter.rs`); the Claude adapter
  keeps `ANTHROPIC_` (`KEPT_PREFIXES` in `host/src/adapters/claude/mod.rs`).
- Claude's child gets `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB=1` (`SUBPROCESS_SCRUB_VAR` in `launch.rs`, set in the launch
  spec after the strip, and in `ask_launch_spec`). Tests that said the plain spec's `env` is empty now say it holds
  only this variable (`launch.rs`, `instructions.rs`, `repo_instructions.rs`, `ask.rs`).
- Where it applies: a file or prompt run's phase start (`start_attempt` in `host/src/file_run.rs`), and a Claude ask
  (`start_claude` in `host/src/ask_runner.rs`). An ACP ask's environment was already a whitelist (`PATH`, `HOME`, the
  entry's `env` and `secrets`, the run markers); it gets the git triple and nothing else changes.
- Left unscrubbed, each because it is Collide's own call or needs the person's credentials (a comment at each site):
  `read_claude_version` in `file_run.rs` (`claude --version`, no agent); `claude_first_run_checks` in `daemon.rs` (the
  version and sign-in checks of `claude`, which need the person's own sign-in); `sources.rs` (a pack's provider process
  talks to the person's own services, such as GitHub, and is no agent's child). `hooks.rs` has the doc comment that
  Stage 7 calls the scrub for hooks that run beside an agent, and keeps `for_child` for the ones that need credentials
  (provider writes, `integrate`).
- The keep list: registry key `run.env_keep`, new registry type `ValueType::StringList` (schema `array` of non-empty
  text), `per_user`, no default. `RunSettings.env_keep`; the user's `config.yaml` and the board's user file are read
  together (`host/src/env_keep.rs`, never the repo's file); `repo_file_refusals` refuses it in the repo's file naming
  the key, with the reason that a committed list would hand the person's secrets to agents. A bad value in a user file
  is refused at `run.start` with the file's own message; a keep list read at the phase start that fails refuses the
  phase.
- The record: `RunRecordResult.env_removed` (names, sorted, omitted when empty). It is kept in the run's context
  (`RunContext.env_removed`, saved with it) and set at each phase start. `pnpm gen` was run; schemas and the pack SDK's
  generated types changed for `ConfigFile` and `RunRecordResult`.
- The run token: `crate::ui_tools::random_token()` (32 random bytes as hex) written by `write_atomically` to
  `<run folder>/token`, mode 0600, at each phase start; removed when the phase ends, pauses or fails, as the ask's
  `mcp.json` is removed at the end of the ask. The token is not in argv or the environment. Nothing reads it yet: it is
  the file the later items (the run's endpoint) will name.
- Tests, new: `core/tests/env_scrub.rs` (14), `core/tests/env_keep.rs` (12), `host/tests/base_env.rs` (12 added),
  `host/tests/git_sign_in.rs` (3, real `git credential fill`, temp `HOME`, a temp `GIT_CONFIG_SYSTEM`, no network, each
  child killed and reaped), `host/tests/adapters/claude/scrub.rs` (8, over fake Claude, login shell `env -i`),
  `ask_run.rs` (3 added: the ask child's env, the keep list, the entry's `secrets` still arriving), and two ACP ask
  tests that now expect the git triple. Eighth-key updates in `core/tests/settings_registry.rs`, `settings_layers.rs`,
  `host/tests/config_get.rs`, `config_process.rs`, `config_command.rs`. The generic tests use stand-in names (`AGENT_`,
  `GATEWAY_`) because the no-names check keeps Claude's variable names inside the Claude adapter.
- Seen red at runtime (a temporary change, then restored): the scrub criterion matching nothing (6 of the 11 host tests
  over fake Claude and ask rigs; 6 of 14 core tests against the old `is_secret_name`; 9 of the 12 `base_env` scrub tests
  against the old behaviour); the git triple left off in the scrubbing form (the two daemon tests of it and the
  `git_sign_in` form test) and its key misspelled (`with_the_triple_neither_helper_runs`, which runs the real git); the
  token's removal left out (`the_run_token_is_a_file...` times out waiting); the Claude variable left out of the launch
  spec (the two child tests); the ACP ask tests expecting the triple before it was added. Not seen red: the registry and
  `env_keep` tests, the schema test (they were written with the types), and the keep-list and record tests whose red is
  covered by the criterion mutation.
- Checks run: `cargo build --workspace`, `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo fmt --all --check`, `pnpm test` (including the Playwright suite), `pnpm typecheck`,
  `pnpm --filter @collide/app build`, `pnpm build:packs --out <temp>/packs`, `pnpm check`. The results are in the report
  that came with this build.

### Decisions for the owner

- The git triple is forced last, after the entry's and role's `env`, so no layer turns git's sign-in back on. A role
  that wants git's helper has no way to ask for it; the keychain helper stays off for every agent child, including the
  ones a later gate command starts.
- The scrub removes `GITHUB_TOKEN` and `GH_TOKEN` from Claude's child, and `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` does not
  (S15 measured it leaving them). A run that needs `gh` has to name them in an entry's `secrets` or in `run.env_keep`.
- `run.env_keep` replaces nothing: the user's list and the board's are joined, each name once. The plan says "per-board
  keep list in the user's file"; the global list is an addition for the same file, which is the same trust.
- The keep list is read by `ask.start` and at each phase start, and a file that cannot be read refuses the phase. The
  other choice, running with the whole scrub, would hide a typo; running with none would fail open.
- `env_removed` is read from the run's context, so a file run that has ended and been forgotten across a daemon restart
  shows none (as `guard_mode` does). Persisting it on the phase record is a small follow-up if the record page needs it
  for old runs.
- Proposed plan text for "The scrub": "`run.env_keep` (the user's `config.yaml` and the board's user file, never the
  repo's) lists the names a run's agent keeps; an adapter keeps its own sign-in family (`ANTHROPIC_*` for Claude).
  The run record names what was removed, never a value."

### Not done, by design

- Calling the scrub for gates and workspace hooks: Stage 7 (`hooks.rs` says so).
- Reading the run token anywhere: the run's endpoint (later items).
- A Settings page control for `run.env_keep`: `config set run.env_keep '["NAME"]'` and the file work; the page shows the
  key as any key without a display name.
- The read-only `run.record` field in the app's pages: the window does not show `env_removed` yet.
- The Windows and Linux equivalents of anything here (the git triple and the scrub are not platform specific; the
  token's mode 0600 is Unix).
