---
id: ts-0248-nz
kind: task
status: done
title: "Allowed hosts from the pack and the board"
owners: []
links:
  - { type: blocked-by, to: ts-0247-vb }
---

## Goal

Stage 3e says the snapshot's network list "holds the pack's and the board's hosts", but no field declares them today:
`hosts.yaml` lists git-fetch hosts, and `BoardTrustReview.hosts` is for the trust screen. This item declares them and
resolves one list per run, which `ts-0249-zx` writes into the sandbox's network list and `ts-0256-jw` names in the
prompt. A host on the list is reached unasked; any other host raises `ts-0253-et`'s card.

Coordinator's decision (2026-12-02): an optional `hosts` list in the pack manifest (0.7, `pack.yaml`), and a
per-board `hosts` key in the person's layer. The repo's own board file may not set it, as it may not set the run mode
(`ts-0246-ft`): a repo that listed its own hosts could open the way out for a planted test.

## Success criteria

- **The pack's hosts.** The pack manifest takes an optional `hosts`: a list of host names, lowercase, no scheme, no
  port, no path, no wildcard. A malformed entry fails the pack's load with a problem that names the entry, as other
  manifest errors do. The schema and the generated types are regenerated (`pnpm gen`).
- **The trust screen** lists a pack's hosts with the words "Runs may reach these hosts without asking". The manifest
  is already in the pack's trust hash, so a changed list asks for trust again; a test shows it.
- **The board's hosts.** A per-board key in the settings registry (0.7, "Run guardrail keys"; the key's name is an
  item decision), of `ts-0247-vb`'s string-list type, set in the person's layer. Set in the repo's board file, it is
  refused with a problem naming the key, as the run mode is.
- **The run's list** is the union of the hosts of the pack whose role the phase runs and the board's hosts,
  lowercased, deduplicated and sorted. One function in `core` makes it, with no IO. A host that serves git
  (`ts-0253-et`'s list) is left off with a problem naming it, since such a host is only ever allowed for one phase
  (owner, 2026-12-02).
- The list is recorded on the run, so a later look at the run says which hosts it could reach.

## Tests

Write these first:

- Core: the union of a pack's and a board's hosts, lowercased, deduplicated and sorted; an empty list when neither
  has any; a git-serving host left off with its problem.
- Core: a manifest `hosts` entry with a scheme, a port, a path, a wildcard or upper case fails the load, naming it.
- Host: the board key in the repo's board file is refused, naming the key; in the person's layer it is read.
- Host: the run's record holds the resolved list.
- App unit: the trust screen lists a pack's hosts with their words, and shows nothing for a pack with none.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The snapshot's sandbox settings" (the network list) and "A host the run wants";
  0.7, the pack manifest and "Run guardrail keys"; 0.11 for the trust screen.
- Built after `ts-0247-vb`, which adds the string-list type, and before `ts-0249-zx`, which writes the list.
- The stage names no criterion for where hosts come from (a gap in the stage's text); the criteria here are the
  split's (2026-12-02).
- No new dependency. Area: `core` (the manifest type, the settings registry, the resolve function), `host` (the board
  key's layer check, the run record), `app/src/` (the trust screen), schemas and generated types.

### Built

- The rule: `core/src/run_hosts.rs` (new). `check_host(host)` accepts a lowercase host name and refuses, with a
  `HostProblem` that says why, a scheme (`://`), a wildcard, a path, a port, upper case, an empty entry and anything
  that is not dot-separated labels of letters, digits and hyphens. `resolve_run_hosts(pack, board, git_hosts)` is the
  one pure function: the union of the pack's and the board's hosts, lowercased, each once, sorted, as `RunHosts {
  hosts, problems }`. A host in `GIT_HOSTS` (`github.com`, `gitlab.com`, a public constant for `ts-0253-et` to reuse)
  or in the caller's `git_hosts` is left off, with one problem per host that names it. `RunHosts` is serializable so
  the run's context can hold it.
- The pack's hosts: `PackManifest.hosts` (`core/src/pack.rs`, optional list of text, none by default).
  `check_manifest` (`core/src/pack_check.rs`) refuses a bad entry with the new `ManifestError::BadHost`, whose text
  names the position (`hosts[1]`), the entry and the reason; the pack's load fails with it as it does for other
  manifest errors. `pnpm gen` was run: `schemas/` and `packages/pack-sdk/src/generated/` are in step.
- The trust screen: `PackReview.hosts` and `HOSTS_WORDS` ("Runs may reach these hosts without asking") in
  `core/src/trust.rs`, `PackReviewData.hosts` (omitted when empty) in `core/src/owner/config.rs`, filled by
  `review_data` in `host/src/pack_manage.rs` and carried by `render_review` in `host/src/pack_cli.rs`, so the CLI's
  prompt prints the same line. The app's `PackReview.tsx` (shared by the trust window and the add-a-pack window) shows
  the hosts as a short list under the words, in the style of "It runs", and nothing for a pack with none. No existing
  words changed. The manifest was already in the pack's trust hash: a test shows a changed list asks again.
- The board's hosts: registry key `run.hosts` (`RUN_HOSTS_KEY`, `core/src/settings_registry.rs`), a `StringList`,
  `per_user`, no default; `RunSettings.hosts` in `core/src/settings.rs`. It is in the user's `config.yaml` and the
  board's user file, never the repo's: `repo_file_refusals` refuses it by the registry and the text says why (a repo
  that listed its own hosts could open the way out for a planted test). `check_config_file` refuses an entry that is
  not a host name (read in lower case) with `SettingsError::BadHost`, naming the key and the entry.
- The reader and the run: `host/src/run_hosts.rs` (`resolve(home, board, pack_hosts, git_hosts)`) reads the two user
  files as `env_keep.rs` does, checks each entry, and calls the pure function. `start_attempt` in `host/src/file_run.rs`
  calls it at each phase start and keeps the result in `RunContext.hosts` (`#[serde(default)]`); a bad entry refuses the
  phase naming the file and the key. `FileRuns::hosts_of` and the daemon's `run.record` fill the new
  `RunRecordResult.allowed_hosts` and `allowed_hosts_problems` (each omitted when empty).
- Where the inputs come from today: the phase is the built-in builder role, whose pack (`collide`) lists no hosts, so
  the pack's list passed is empty. The git hosts are the board repository's remotes (next bullet). Stage 8, which runs
  a pack's workflow phases, passes the manifest's `hosts` of the pack that owns the phase's role. `ts-0249-zx` reads
  `RunContext.hosts` where it writes the snapshot.
- Git hosts from the board's remotes: `remote_hosts(env, repo)` in `host/src/run_hosts.rs`, public, for `ts-0253-et`
  to reuse for its git-host card. For each name `git remote` lists it runs `git remote get-url --all` and `git remote
  get-url --push --all`, so `insteadOf` and `pushInsteadOf` rewrites apply, converts each URL with
  `collide_core::lock::url_target`, keeps `UrlTarget::Host` only (a path, `file://` and helper remote give none), and
  returns the hosts lowercase, each once, sorted. Git runs through the workspace's `Git` helper (`LC_ALL=C`, no prompt,
  the daemon's `git_env`) and reads local files only: no network. `start_attempt` passes the result as `git_hosts` to
  `resolve_run_hosts`, with the repository the run's worktree comes from (`RunContext.repo`, the main checkout), for
  a prompt run and a task-file run alike (coordinator's change: the builder first passed none for a file run). A run
  whose remotes cannot be read (folder gone, git not run, bad config) is refused, naming the folder and git's reason,
  as an unreadable keep list is.
- Tests: `core/tests/run_hosts.rs` (18: the union, empty, git hosts left off, the caller's git hosts, the syntax
  table, the manifest's entries, the key, the repo refusal, a bad board entry); `core/tests/trust.rs` (review hosts
  and words); `host/tests/adapters/claude/run_hosts.rs` (13: record empty, board's file, both files, a file run, a git
  host, a bad entry refuses the start, the repo's file not read, the board's remote host left off with a problem, a
  file run's remote host left off with a problem; and
  the remotes function: four hosts across a fetch URL, a scp-style URL with capitals, a push URL, an `insteadOf`
  rewrite and a path remote, a `pushInsteadOf` rewrite, no remote, a folder that is gone, a config git cannot read;
  14 in all);
  `host/tests/config_get.rs` (the repo's board file refused naming `run.hosts`; the person's layer read, layer `user`;
  key lists updated here and in `config_command.rs` and `config_process.rs`); `host/tests/board_lines.rs` (review
  carries hosts); `host/tests/trust.rs` (a changed hosts list changes the hash and asks again);
  `app/test/first-run.test.tsx` and `app/test/settings-page.test.tsx` (the hosts and their words, nothing for a pack
  with none); `app/browser/fake-first-run.spec.ts` (the window in Chrome; world `trust-board-hosts`).
- Seen red at runtime (git hosts): the five remotes tests and the host record test against a stub that returned no
  hosts (4 of 13 host tests failed; the no-remote and record-empty ones are true of a stub); the file run's remote
  test against the code that passed none for a file run. The core function and
  syntax tests, the manifest and board-entry tests (against a stub that returned an empty list and accepted every
  host: 8 of 17); the host record tests (the resolve call left out of `start_attempt`: 4 of 7); the review tests in
  core and `board_lines` (the hosts copy left out of `pack_review`); the two app tests (before the component showed
  them). Not seen red: the repo-file refusal, the key tests and the `config_get` tests (the registry's `per_user` flag
  and the struct field give them at once), the hash test (the manifest was already hashed), the record-empty,
  bad-entry and repo-file-not-read host tests (true of the old code too), and the Playwright spec (written with the
  component).
- Checks run: `cargo build --workspace`, `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo fmt --all --check`, `pnpm test`, `pnpm typecheck`, `pnpm --filter @collide/app build`,
  `pnpm build:packs --out <temp>/packs`, `pnpm check`, the Playwright suite. After the git hosts change: fmt, clippy and
  nextest. The results are in the reports that came with this build.

### Decisions for the owner

- Key name: `run.hosts`, beside `run.guard_mode` and `run.env_keep`. The alternative, `run.allowed_hosts`, says more but
  repeats the record's field name; the short one matches its neighbours.
- The key is read from the user's `config.yaml` (every board) and the board's user file, joined, as `run.env_keep` is.
  The item says "per-board"; the global list is the same trust and saves repeating a registry host for each board. If
  you want per-board only, drop the global read in `host/src/run_hosts.rs`.
- A git host in a list is left off with a problem and the run goes on, rather than refusing the start: the person's
  other hosts still work, and the problem is on the record. The alternative (refuse) is louder; recommend keeping the
  record's problem and letting `ts-0256-jw` name it in the prompt.
- A bad entry (scheme, port, path, wildcard) in the board's key refuses the phase, as a bad keep list does; upper case
  in the board's key is accepted and lowercased, while the manifest refuses it (the item says lowercase there).
- The refusal sentence for the repo's file: "a repo that listed its own hosts could open the way out for a test it
  planted".
- Forge host (the owner's idea, 2026-12-02): no separate forge setting. The run's repository's remotes are the git
  hosts, so a self-hosted GitLab, a Gitea or a corporate host is left off the list without a setting naming it. A
  host that is left off is allowed for one phase at a time, when it is asked about (`ts-0253-et`). Subdomains of a
  git host go with it (`gist.github.com`, `api.github.com`; coordinator's change, with its test).
- Proposed plan text, 0.7 Run guardrail keys: "`run.hosts` (the user's `config.yaml` and the board's user file, never
  the repo's) lists hosts a board's runs may reach without asking, besides the `hosts` of the pack whose role the phase
  runs. A host that serves git is left off with a problem."

### Not done, by design

- Writing the list into the sandbox's network list: `ts-0249-zx`. Naming it in the prompt: `ts-0256-jw`.
- The git hosts list proper and the card for a host not on the list: `ts-0253-et`. It reuses `GIT_HOSTS` and
  `remote_hosts`.
- The manifest's `hosts` of the pack that owns a phase's role: Stage 8 (workflow phases of a pack). Today's phase is
  the built-in builder, which lists none.
- A Settings page control for `run.hosts`: `config set run.hosts '["example.com"]'` and the files work; the page shows
  the key as any key without a display name.
- Persisting the list on the phase record for a run the daemon forgot across a restart: like `env_removed`, the record
  shows it for a run the daemon holds a context of.
