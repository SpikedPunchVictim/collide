---
id: ts-0336-rv
kind: task
status: done
title: "Reviewers: harden ReadOnlyReviewerAdapter git, config, and cwd isolation"
owners: []
links:
  - { type: blocked-by, to: ts-0330-hq }
---
## Goal

Close the untrusted-worktree `cwd` and `.git/config` exposure in `ReadOnlyReviewerAdapter` (`ts-0330-hq`) by isolating
git configuration, reviewer config/cache roots, and (where supported) the reviewer's working directory on top of Stage
3f's Seatbelt + egress proxy boundary.

## Success criteria

- `ReadOnlyReviewerAdapter` (`host/src/adapters/readonly_reviewer.rs`) injects fail-closed git-hygiene environment
  settings into every reviewer launch: `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null`, and `GIT_CONFIG_COUNT`
  overrides disabling `core.hooksPath` (`/dev/null`), `diff.external` (empty), `core.fsmonitor` (`false`), and
  `core.pager` (`cat` / empty) so an untrusted worktree's `.git/config` cannot execute arbitrary commands during review.
- Each reviewer phase receives isolated per-phase `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` roots under a neutral temp
  directory (without breaking provider auth lookup) so project-local CLI plugins, hooks, or MCP configs in the worktree
  are not auto-loaded.
- Evaluate and document (with a real-CLI check for Codex and Gemini) whether `cwd` can move to a neutral empty
  directory while passing the read-only worktree path explicitly; apply neutral `cwd` for each CLI that supports it.

## Tests

- Contract test planting a `.git/config` with `core.hooksPath` and `diff.external` (pointing to a marker script) inside
  a test worktree and proving that invoking `git` under `ReadOnlyReviewerAdapter`'s launch environment never executes
  the planted hook or external diff command.
- Existing `host/tests/readonly_reviewer.rs` contract tests and Seatbelt write-deny tests continue to pass.

## Notes

- Motivation and comparison with `OrchestratorInc/agent-orchestrator` ADR 0002 (`reviewgateway`) are recorded in
  `docs/research/agent-orchestrator.md` (§2A).
- Does **not** build a full IPC/network `reviewgateway` server; Stage 3f's Seatbelt `(deny file-write* (subpath ...))`
  and egress proxy remain the primary OS containment boundary.

### Built

- `host/src/adapters/readonly_reviewer.rs`:
  - **Git hygiene.** `launch()` strips every inherited `GIT_*` variable (`EnvStrip.prefixes`) and injects
    `git_hygiene_env`: `GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_SYSTEM`/`GIT_CONFIG_GLOBAL=/dev/null`, `GIT_PAGER=cat`,
    `GIT_TERMINAL_PROMPT=0`, and `GIT_CONFIG_COUNT` entries `core.hooksPath=/dev/null`, `core.fsmonitor=false`,
    `core.pager=cat`, `core.attributesFile=/dev/null`, `credential.helper=` and `diff.external`.
  - **`diff.external` cannot be emptied** (measured, git 2.50.1): git tries to run the empty command and `git diff`
    dies (`external diff died`). It is set instead to `EXTERNAL_DIFF_SHIM`, a shell function printing a plain
    `diff -u` with `a/`/`b/` labels, so `git diff` keeps working and the planted command never runs.
  - **Attribute drivers** (beyond the criteria; measured): a planted `filter.<d>.clean` and `diff.<d>.textconv` ran
    under the hygiene above. `GIT_ATTR_SOURCE` is set to the empty tree of the repository's object format (SHA-1 or
    SHA-256; a SHA-1 tree in a SHA-256 repository is fatal, measured), so the worktree's `.gitattributes` assign
    nothing. `$GIT_DIR/info/attributes` is still read (measured), so `launch()` also reads the repository's config
    once (`read_repo_git_config`, `git config --list -z`, which runs nothing) and neutralizes every driver and
    transport command it defines (`neutralized_value`): `filter.*.clean|smudge` → `cat`, `filter.*.process` → empty,
    `diff.*.textconv` → `cat`, `diff.*.command` → the shim, `merge.*.driver`, `remote.*.uploadpack|receivepack`,
    `gpg[.*].program` → `false`. A config that cannot be read refuses the launch (fail closed).
  - **Seatbelt**: the reviewer profile now also ends in `(deny file-write* (subpath <git dir>))`, so the reviewer
    cannot add a driver after the launch read it.
  - **XDG roots**: each phase gets `<run temp>/reviewers/<phase>-<session>/{config,cache}` as `XDG_CONFIG_HOME` and
    `XDG_CACHE_HOME` (`ReviewerPhaseDirs`). `HOME` is untouched, so `~/.codex` and `~/.gemini` sign-in still resolve.
  - **Neutral `cwd`**: on by default for both CLIs (`supports_neutral_cwd`, `with_neutral_cwd(false)` opts out). The
    CLI starts in the phase's empty `cwd/` folder; Codex gets `--skip-git-repo-check` (its `read-only` sandbox reads
    any path), Gemini gets `--include-directories <worktree>`, and the first turn names the worktree path
    (`COLLIDE_REVIEW_WORKTREE` is set too). Project-local `.codex/`, `.gemini/settings.json` (MCP servers, hooks),
    `AGENTS.md` and `GEMINI.md` are then not auto-loaded. Evidence is the CLIs' documentation (inferred): neither CLI
    is installed on the build machine, so the real-CLI check is the opt-in
    `opt_in_real_cli_neutral_cwd_reads_the_worktree` (`COLLIDE_SMOKE_REVIEWER_CLI=codex|gemini`), for the owner.
- `host/src/base_env.rs`: `for_scrubbed_child` used to write `GIT_CONFIG_COUNT=1` (git's sign-in off) over any
  layer's git config, which would have dropped all but the first hygiene entry once the reviewer runs through the
  scrub. `turn_git_sign_in_off` now appends `credential.helper=` after a layer's complete `GIT_CONFIG_*` entries, and
  falls back to the old triple for a count from the base or one that does not add up.
- Tests (`host/tests/readonly_reviewer.rs`, real git): a repository planting `core.hooksPath` (three hooks),
  `diff.external`, `core.fsmonitor`, `core.pager`, `pager.diff`, two filter drivers, a textconv driver and a
  `diff.<d>.command` (assigned from `.gitattributes` and from `.git/info/attributes`), `gpg.program` and
  `log.showSignature` fires them in a control run and fires none under the launch environment layered as the scrub
  layers it, across `diff`, `diff --cached`, `diff HEAD`, `status`, `log -p`, `show`, `add`, `checkout` and
  `commit`; `git diff` output still shows the change. Plus the config read (SHA-1 and SHA-256), the driver table,
  per-phase XDG roots and empty neutral `cwd`, the fail-closed refusal, the git-dir deny rule and a `sandbox-exec`
  check of it, and the `base_env` merge unit tests.

### Remaining

- The owner's real-CLI check of the neutral `cwd` for Codex and Gemini (the opt-in test above). If a CLI cannot read
  the worktree from there, `with_neutral_cwd(false)` keeps the git hygiene and XDG roots.
- The `sandbox-exec` checks (`seatbelt_denies_a_real_git_dir_write_under_the_reviewer_profile`, and Stage 3f's
  existing `containment_3f`) cannot run inside the agent's own sandbox (`sandbox_apply: Operation not permitted`);
  run them from a normal shell.
