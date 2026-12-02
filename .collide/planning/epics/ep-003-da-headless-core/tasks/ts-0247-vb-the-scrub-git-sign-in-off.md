---
id: ts-0247-vb
kind: task
status: ready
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
