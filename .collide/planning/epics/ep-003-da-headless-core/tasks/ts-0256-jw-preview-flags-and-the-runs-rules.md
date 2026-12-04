---
id: ts-0256-jw
kind: task
status: done
title: "Preview flags and the run's rules in the prompt"
owners: []
links:
  - { type: blocked-by, to: ts-0255-jc }
---

## Goal

Two things that make the guard legible, both read from the same plan as `ts-0249-zx`'s settings: the person's own Claude
settings that change how a run asks, flagged before the run starts and blanked where they carry a secret; and a short
generated block in the role prompt that tells the agent its rules, since `operation not permitted` explains nothing
(S14 design).

## Success criteria

- **Flags** (0.3, "The run preview's flags"). `read_user_config` (`host/src/adapters/claude/user_config.rs`) reads
  from the person's Claude settings: their `permissions.allow` rules, their `permissions.defaultMode`, their
  `PreToolUse` hooks (read today: `HookFlag::PreToolUse`) and their `env` names that are secret-shaped by `ts-0247-vb`'s
  test (a new `EnvFlagKind`; names only, never values). `UserConfig` carries them, sorted. The user-config fingerprint
  (`user_config_fingerprint`; 0.13) includes them, and the builder updates the tests that pin its shape.
- **Where they show.** The launch-facts method of `ts-0246-ft` returns the flags, each with a plain sentence saying what
  it can change ("your own allow rule `Bash(git:*)` lets that command run without asking", "your default mode
  `acceptEdits` ...", "your hook `<name>` can change or allow a command before Collide's rule", "your `env` sets
  `MY_API_KEY`; Collide blanks it for this run"), and the Loop page's launch panel lists them. `run.preview` has no
  daemon handler, so the criterion "flagged in the run preview" is met by this method; Stage 8's
  preview embeds the same result.
- **Blanked.** A secret-shaped name in the user's `env` is written blank in the snapshot's settings `env`, in both
  modes (S15 P5 measured Claude's own scrub keeping some). The blank arrives blank in the agent's Bash: the
  snapshot's blank won over the person's value (`ts-0243-zv`, measured). This item writes the blank and records the
  name on the run, as `ts-0247-vb` records the scrub (names only).
- **`ask everything` and the person's hook.** Open question 27 (answered): in `ask everything` the preview flags
  the person's `PreToolUse` hooks and Collide does not force an ask over them; in `contained` it changes nothing,
  since Collide's `deny` still wins (S15 R3). The flag's sentence says which mode the run is in.
- A fixture user settings file with a secret-shaped `env` name, an allow rule, a default mode and a `PreToolUse`
  hook is flagged with all four.
- **The rules in the prompt.** `agent_of` in `host/src/adapters/claude/snapshot.rs` (the `--agents` object's
  `prompt`) appends a short block, generated from the plan, after the role's prompt: the writable folders (worktree,
  run temp, the board's cache when it exists, the board's extra write paths), the hosts the run may reach, the
  commands that are blocked and what to do instead ("commit locally; Collide merges your branch when the person
  accepts it"), and in `ask everything` that each command asks.
- **Which tests to run** (owner, 2026-12-02; open question 30). The block tells the agent to run the fast suites in
  its sandbox: builds and unit tests. It says the full suite is the board's check, which Collide runs outside the
  agent's sandbox, the way CI runs it, so the agent does not run it or try to make it pass inside. It names what
  fails inside the sandbox and belongs to the board's check: browser suites, tests that list processes or open a
  terminal, and tests that need a socket under a fixed `/tmp` folder (`ts-0243-zv`, measured: Chrome did not start,
  set-uid `/bin/ps` did not start, there were no PTYs).
- The block is plain sentences, under a short fixed length the builder sets and tests, and it holds no command text
  from a task and no secret.
- The block and the settings come from one source: a test that every path in `allowWrite` and every host in
  `allowedDomains` is in the block, and that nothing is in the block that is not in the settings.
- The block is the only explanation for an ACP agent, whose deny drops its message (0.3); it is built for the
  adapter-neutral prompt where the code allows. The builder says where the ACP prompt is built and leaves it unchanged
  if that needs another item.

## Tests

Write these first:

- Host, `user_config`: a fixture user settings file with an allow rule, a default mode, a hook and a secret-shaped
  `env` name returns the four flags, sorted, with no value for the `env` name; a file with none returns none; a file
  that cannot be read leaves the part out as today.
- Host: the fingerprint part changes when an allow rule changes and not when an unrelated key does.
- Host: the snapshot's settings `env` holds each flagged name as an empty string; the golden settings for both modes
  (`ts-0249-zx`) still validate against the vendored schema.
- Host: the launch-facts method returns the flags, and for `ask everything` the hook sentence names the mode.
- Host: the prompt block holds the worktree, the run temp, the board's extra write paths and each allowed host, the
  blocked commands, and the tests sentence naming the board's check; it matches the settings (the one-source test);
  it is the same text for a fixed plan.
- Host, fake Claude: the `--agents` object's `prompt` ends with the block.
- App unit: the launch panel lists the flags with their sentences and none when the list is empty.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The run preview's flags", "The run's rules in the prompt" and the scrub
  criterion's last sentence; 0.3; open questions 27 and 30. The rules-in-the-prompt bullet has no criterion of its
  own in the stage (a gap in the stage's text); the success criteria here are the split's (2026-12-02).
- The person's `~/.claude` settings are read, never written, and read by the daemon as `read_user_config` does today
  (a fixture file in tests, never the real home).
- Area: `host/src/adapters/claude/{user_config,snapshot}.rs`, `host` (the launch-facts method), `core` (its result
  type),
  `app/src/loop/`.

### Built

Backend only, as the brief scoped it; the Loop page does not render the flags yet (mock note 76 is under review).

- **Flags** (`host/src/adapters/claude/user_config.rs`). `UserConfig` has `allow_rules` (sorted, each once) and
  `default_mode`; `read_user_config` reads `permissions.allow` and `permissions.defaultMode` (a wrong shape is a
  `Shape` error naming the key, as `hooks` and `env` are). `EnvFlagKind::Secret` flags an `env` name that
  `collide_core::env_scrub::is_secret_shaped` passes, names only (the fingerprint and the flags).
  `user_config_fingerprint` adds `allow_rules` and `default_mode`.
- **Sentences** (`host/src/adapters/claude/user_flags.rs`, new). `user_flags(&UserConfig, GuardMode)` gives the flags
  of four kinds, sorted by kind and then name, each with its sentence for the run's mode.
- **Wire** (`core/src/owner/run.rs`). `UserFlag { kind, name, sentence }`, `UserFlagKind`
  (`allow_rule`, `default_mode`, `hook`, `secret_env`), `RunGuardResult.flags` (absent when empty) and
  `RunRecordResult.env_blanked` (absent when empty). Both registered in `core/src/schema.rs`; `pnpm gen` run.
- **Launch facts** (`host/src/guard_mode.rs` `facts`) reads the person's Claude settings through
  `read_user_config(home, None)` and fills `flags`. A file that cannot be read leaves them out.
- **Blanking.** `SandboxPlan.blank_env` (`core/src/sandbox_plan.rs`); `snapshot.rs` `settings` writes each name as
  `""` under `env`, in both modes, and no `env` key when there is none. The blank list comes from the `env` object
  alone: `read_blanked_env` (`user_config.rs`) shares `load_settings` with `read_user_config` but never reads the
  permissions or the hooks, so a wrong shape there (`permissions.allow` not a list, a bad hook) does not stop the
  blanking. `file_run.rs` `prepare_start` calls it (new `read_blanked_env` method), sets `plan.blank_env` and
  `ctx.env_blanked` (`RunContext`, serde default); the whole `read_user_config` read is kept for the fingerprint and
  `record_fingerprint` takes it instead of reading again (a failed read is logged and leaves the fingerprint part
  out, as before). `daemon.rs` fills `env_blanked` through `FileRuns::env_blanked_of`.
- **The Asking line, Ask everything** keeps "except commands that start with collide" because code grants it:
  `launch_spec` puts `--allowed-tools Bash(collide:*)` (`ALLOWED_TOOLS`, `host/src/adapters/claude/launch.rs`) on the
  line in both modes, and `collide-guard` only denies. The settings carry no other allow rule and
  `autoAllowBashIfSandboxed` is false, so that is the only exception; a test pins all of it.
- **Edit sentence, Ask everything**: "Your allow rule `<rule>` lets those edits run without asking you, even in Ask
  everything."
- **The rules block** (`core/src/rules_block.rs`, new). `rules_block(&SandboxPlan)`: a header and five labelled
  lines (Writable, Hosts, Blocked, Asking, Tests). One source: `SandboxPlan::writable()` (new, with `WriteKind`)
  lists every writable place, and `sandbox_settings` builds `allowWrite` from it; the hosts line is `plan.hosts`,
  which is `allowedDomains`. The Blocked line is `NEVER_LIST`, with `gh` and `kubectl` (more than 12 entries each)
  named once. `RULES_BLOCK_MAX_CHARS` is 3000; a realistic plan is about 2200. `snapshot.rs` `agent_of` appends the
  block after the role's prompt.
- **ACP.** The ACP prompt is built in `host/src/adapters/acp/mod.rs` (`AcpAdapter::session`, which hands
  `request.prompt` to `AcpOptions::first_prompt`). It is left unchanged: an ACP phase has no role prompt and no
  sandbox rendering until Stage 3f, so a block there would state rules nothing enforces, and it would change the
  first turn the ACP tests pin. `rules_block` is adapter-neutral, so Stage 3f calls it.
- **Golden settings.** Both goldens now carry `env: { "MY_API_KEY": "" }` so the schema check covers `env`.

Tests. Core `core/tests/rules_block.rs` (12: paths, hosts, none-host, blocked line and every never-list entry,
asking per mode, tests sentence, same text, length, nothing the run is kept out of, `writable` order). Host
`user_config.rs` (11 new: the fixture's four, no leak, sorted and once, none, `ANTHROPIC_*` not flagged,
`config: none`, wrong shapes, fingerprint on a rule change and not on an unrelated key, fingerprint on mode and
secret name, the env-only reader with a wrong shape elsewhere and its empty and error cases; the empty-part pin gained
two keys), `user_flags.rs` (12, new), `guard_mode.rs` (3: flags with sentences, hook sentence by mode, unreadable
file), `snapshot.rs` (4 new, 1 changed), `sandbox_settings.rs` (8 new: the one-source test in both modes, blank env
through the daemon in both modes, none to blank, unreadable file, the prompt of a run ends with the block and matches
its settings, a wrong shape in the permissions or hooks still blanks, an `env` that is not an object blanks nothing,
the Asking line's one exception is the launch line's). Fixture `fixtures/user-settings-guard.json`.

Seen red at runtime: the four-flags, sorted, fingerprint and wrong-shape `user_config` tests failed with the
reader unchanged; all `user_flags` sentence tests and the two launch-facts flag tests failed with `user_flags` and
`facts` stubbed to return none; seven `rules_block` tests failed with `rules_block` stubbed to `""`; the three
`snapshot.rs` prompt tests failed before `agent_of` appended the block; the through-daemon blank-env test failed
before `file_run` set `blank_env`; `each_blanked_env_name...` failed with the `env` insert disabled; the one-source
test failed with the Extra paths left out of the block's Writable line. Tests that held only for the unchanged
behavior (no flag, `config: none`, `ANTHROPIC_*` not flagged, no `env` key, unreadable file) passed trivially. The
schema golden test failed once when the goldens were rewritten, as designed.

### Decisions for the owner

- **`ANTHROPIC_*` names are not blanked.** `ANTHROPIC_AUTH_TOKEN` in a person's settings `env` is secret-shaped, but
  it is how `claude` reaches their gateway, and Collide's scrub keeps the family (`KEPT_PREFIXES`). Blanking it would
  break the run. Alternative: blank it too. Recommend as built.
- **The person's `run.env_keep` names are not read here.** A name the person keeps in the scrub is still blanked if
  it is also in their Claude settings `env`. Alternative: read `env_keep` for the board and skip those names.
  Recommend a small follow-up if the owner wants the two lists to agree.
- **Allow-rule sentences by tool** (from `sandbox_settings`): `Bash` in `contained` is allowed already, in
  `ask_everything` it is dropped; `Edit` and `Write` the same for the worktree; every other tool (`WebFetch`, MCP)
  has no rule of Collide's in either mode, so the person's rule alone lets it run unasked. The Edit sentences are
  inferred from rule precedence, not measured: unmeasured is that a person's `Edit` allow lets an edit outside the
  worktree run unasked in `contained`. Worth one real check in `ts-0259-tq`.
- **The hook sentence says "tool calls", not "each command"**, since a hook's matcher may name any tool, and it
  names the mode as the item asked: "In Ask everything it can let a command through before Collide asks you." /
  "In Contained, Collide's fence still holds over it."
- **A default mode of `default` is not flagged**: it changes nothing. The default-mode sentence is the same in both
  modes, since `--permission-mode default` is on every launch line (`FIXED_ARGV`, one construction site, pinned by
  `launch.rs`).
- **Only `PreToolUse` hooks reach the launch facts.** The other three flagged events and the context and endpoint
  `env` flags stay in the fingerprint and the older preview data. Alternative: list them too.
- **The facts read the settings as `config: user`** (the launch line's default), since `run.guard` names no role. A
  role with `config: none` loads none of it, so the launch would over-warn for such a role.
- **The allow rule's text is kept** in the fingerprint and the flag. A rule is the person's own pattern and could
  hold a secret (`Bash(curl -H ...)`). Alternative: keep only a count in the fingerprint. Recommend as built; it is
  what the item asked for.
- **`SandboxPlan` gained `blank_env`** rather than a new argument to `snapshot_files` (about twelve callers). The
  alternative is cleaner in name but touches every caller.
- **Asking line, `ask_everything`**: the one exception, "commands that start with collide", is true because of the
  launch line's `--allowed-tools Bash(collide:*)` (both modes; see Built). Alternative: drop `ALLOWED_TOOLS` in Ask
  everything and the clause with it. The plan has no such exception written; propose adding to the guard section:
  "Ask everything asks about every command and edit, but a `collide` command, which the launch line allows."
- **An `env` that is not an object blanks nothing.** Claude cannot apply such an `env` either, so there is nothing to
  write blank; the daemon logs it ("the settings `env` was not read, so none of it is blanked") and the run starts.
  Alternative: refuse the run. A file that is not JSON gets the same treatment. Recommend as built.

### Not done, by design

- The launch panel does not list the flags yet, and the "App unit: the launch panel lists the flags" test is not
  written: the owner is reviewing the layout in the mock (note 76). Follow-up: an app item after that review, which
  reads `RunGuardResult.flags` (already on the wire and generated).
- `run.preview` has no handler; Stage 8's preview embeds the same `RunGuardResult`.
- The rules block is not in an ACP agent's prompt (above): Stage 3f.
- No real-Claude check that the blank wins in both modes for a name set in the person's own file: `ts-0243-zv`
  measured it; `ts-0259-tq` may repeat it.

### Review (coordinating agent, 2026-12-04)

- Two review fixes, built: the blank list reads the settings `env` alone (`read_blanked_env`), so a wrong shape in
  `permissions` or the hooks no longer leaves a secret-shaped name unblanked; and the Edit sentence for Ask
  everything no longer reads as a contradiction.
- The Ask everything line's `collide` exception is true: `ALLOWED_TOOLS` on every launch line. My finding was wrong;
  kept as built.
- `ANTHROPIC_*` not blanked: kept. The launch sets `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` (`SUBPROCESS_SCRUB_VAR`), which
  `ts-0243-zv` measured removing `ANTHROPIC_API_KEY` and `ANTHROPIC_AUTH_TOKEN` from the agent's Bash.
- The other decisions: kept as recommended. The launch panel's flags wait for mock note 76.
