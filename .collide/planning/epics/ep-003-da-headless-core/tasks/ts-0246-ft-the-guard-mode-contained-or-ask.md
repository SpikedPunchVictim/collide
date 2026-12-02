---
id: ts-0246-ft
kind: task
status: done
title: "The guard mode: contained or ask everything"
owners: []
links:
  - { type: blocked-by, to: ts-0244-wb }
---

## Goal

The run's guard mode, as a value of its own: `contained` or `ask everything` (0.3, 0.7). It has a user default, a
per-board value and a per-launch value; the launch wins, then the board, then the default. The run record names the
mode and where it came from, the launch shows both, and a task from an untrusted author always gets `ask everything`
and the launch says why (0.9). The repo's file may not set it. `ts-0249-zx` reads the value to write the snapshot.

**Name.** `core::owner::run::RunMode` already exists and means something else: `Headless` or `Interactive` (the
session's launch mode). The guard mode needs another name and another field: `GuardMode`
with the values `contained` and `ask_everything`, and the field `guard_mode` (coordinator's decision, 2026-12-02).

## Success criteria

- A type `GuardMode` in `core` with the two values, in the generated schemas (`pnpm gen`). Its words on the wire are
  `contained` and `ask everything` as the plan writes them, or the nearest snake-case spelling (an item decision).
- Settings keys (key names are an item decision, as 0.7's "Run guardrail keys" says): a user default and a per-board
  value, both in the user's file. The per-board value lives in the user-and-board layer
  (`core/src/settings_layers.rs`, `user_board`). The registry (`core/src/settings_registry.rs`,
  `COLLIDE_SETTINGS`) has `ValueType::String` only for this; a closed set of values is checked on load, with a
  problem that names the key and the allowed values.
- The repo's file refuses the key: `repo_file_refusals` (`core/src/settings.rs`) lists it, and the load error names
  the key and says why (0.7: a repo's run mode would decide for every developer how much their runs ask; open
  question 14). The same check refuses it in a committed pack or board file if one can carry it.
- A pure resolution function takes the launch value, the board value, the user default and an
  `author_untrusted: bool`, and returns the mode with its source (`launch`, `board`, `default`, `untrusted_author`).
  `author_untrusted` makes it `ask_everything` whatever the other three say.
- `run.start` (`RunStartParams`, `core/src/owner/run.rs`) takes an optional launch value. A run record
  (`RunRecordResult`) carries the resolved mode and its source. **Launch facts.** `run.preview` is a contract with no
  daemon handler (a gap in the stage's text), so the Loop page cannot read the mode from it. So this item
  adds a narrow owner method, `run.guard`, that takes the board and an
  optional launch value and returns the resolved mode, its source and, for an untrusted author, the reason in
  words. `ts-0251-fc` and `ts-0256-jw` add presence and the flags to the same result, shaped so that Stage 8's
  `run.preview` can embed it. The default is `contained`.
- The author-trust signal. No code reads GitHub's `author_association` yet (Stage 6c brings it). This item defines
  the input `author_untrusted` and passes `false` for every run that exists today (a prompt run, a file run). It does
  not invent a source. The stage that brings the GitHub provider wires the signal (a gap in the stage's text).
- Nothing in `host` reads the mode yet except to record and show it; `ts-0249-zx` makes it change the snapshot.
- The name `RunMode` is unchanged and unused for this; no schema or generated type changes name.

## Tests

Write these first:

- Core, resolution: launch beats board beats default; each source is reported; `author_untrusted` forces
  `ask_everything` with source `untrusted_author` over a launch of `contained`.
- Core, settings: the user's file and the board layer accept both values; any other value is a problem naming the
  key; the repo's file with the key is refused, naming it; the refusal list names it.
- Core, owner types: `RunStartParams` and `RunRecordResult` round-trip the new fields; an old payload without them
  deserialises with `None` and resolves to the default; the generated schemas are current (the repo's schema test).
- Host, over fake Claude: a prompt run started with a launch value records it and its source on the run record.
- Host: the launch-facts method returns the mode and its source for a board with each layer set, and the reason for
  an untrusted author. It reads no file the repo's layer controls for this value.
- App unit (`app/test/`, in the style of `loop-page.test.ts`): the launch panel shows the mode and its source, lets
  the person choose a launch value, sends it with `run.start`, and shows the reason when the source is
  `untrusted_author`.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The run mode" and the first Success Criterion; 0.3 (How a Claude run is
  guarded: the two modes); 0.7, "Run guardrail keys"; 0.9 (an untrusted author's task); open questions 14 and 37.
- `ask everything` keeps the sandbox and the hook and drops only `allow: ["Bash"]` and the sandbox's auto-allow (open
  question 37, answered by the owner, 2026-12-02). That is `ts-0249-zx`'s; this item only carries the choice.
- The launch control is a choice on the Loop page's launch panel (`app/src/loop/PromptBox.tsx`); the page's wording
  says what each mode asks about, in plain words.
- Area: `core` (types, registry, layers, refusal) and `host` (carry and record). Small app change in `app/src/loop/`
  for the launch value and the shown source. Schemas and `packages/pack-sdk/src/generated/` are regenerated with
  `pnpm gen`.
- Stage 3e items run one at a time, in order, because they share `core`, `host`, `app/` and the generated files.

### Built

- `core/src/guard_mode.rs` (new): `GuardMode` (`contained`, `ask_everything`; wire words in snake case), `GuardSource`
  (`launch`, `board`, `default`, `untrusted_author`), `GuardChoice`, `GUARD_MODE_KEY` (`run.guard_mode`),
  `UNTRUSTED_AUTHOR_REASON`, and the pure `resolve_guard_mode(launch, board, default, author_untrusted)`: an untrusted
  author first, then launch, board, default, then the built-in `contained`. `RunMode` is untouched.
- Settings: `core/src/settings.rs` (`RunSettings` in `ConfigFile.run`; `collide_keys_set` and `collide_value` carry
  the key; the repo-file refusal names `run.guard_mode` and says why: a repo's run mode would decide for every developer
  how much their runs ask) and `core/src/settings_registry.rs` (`CollideSetting.one_of`, `SettingDefault::Text`, the key
  with `per_user: true`, so `repo_file_refusals` refuses it by the registry and the closed set is its JSON-schema
  `enum`). A bad value in the user's file or the board's file is a problem naming the key and the two words.
- Owner protocol (`core/src/owner/run.rs`, `core/src/owner.rs`, `core/src/schema.rs`): `RunStartParams.guard_mode`
  (optional launch value), `RunRecordResult.guard_mode` and `guard_source` (optional, so a record from before has
  none), and the new owner method `run.guard` (`RunGuardParams { board, guard_mode }` to
  `RunGuardResult { guard_mode, source, reason }`), whose result is a plain struct a later `run.preview` can embed.
  `pnpm gen` was run: `schemas/` and `packages/pack-sdk/src/generated/` are in step.
- Host: `host/src/guard_mode.rs` (new) reads only the user's `config.yaml` and `boards/<id>/config.yaml`, never a repo
  file, and calls the resolver; `host/src/file_run.rs`, `file_run/quick_run.rs` and `file_run/reprompt.rs` resolve at
  the start of a run and store the choice in `RunContext.guard` (`#[serde(default)]`); `host/src/daemon.rs` serves
  `run.guard` and fills the record. `author_untrusted` is `false` at every call site; nothing in host reads the mode
  except to record and show it.
- App (`app/src/loop/`): `guard.ts` (the choices and the words), `state.ts` (`guardChoice`, `guard`), `loop.ts`
  (`setGuardMode`, `run.guard` read after a full load and when a board is chosen or opened, the launch value sent only
  when the person chose one), `PromptBox.tsx` (the "Guard" choice beside "Stop at $", the line for what the mode does
  and the line for its source), `LoopPage.tsx`, `types.ts`, `app/src/owner/methods.ts`. Two fake-owner specs that list
  the window's reads now list `run.guard` (`fake-planning.spec.ts`, `fake-shell.spec.ts`). `host/tests/config_get.rs`,
  `config_process.rs` and `config_command.rs` list the new key.
- Tests: `core/tests/guard_mode.rs` (25), `host/tests/adapters/claude/guard_mode.rs` (14), and additions to
  `core/tests/settings_registry.rs`, `settings_layers.rs`, `board_config_settings.rs`, `owner_protocol.rs`,
  `host/tests/schema_command.rs`; `app/test/loop-page.test.ts` and `loop-view.test.tsx`;
  `app/browser/fake-guard.spec.ts` (3 specs, world `guard-boards`).
- Seen red at runtime (a temporary stub, then restored): the resolver tests and the settings-file tests in core; nine
  of the fourteen host tests (with `host/src/guard_mode.rs` `resolve` ignoring every file; the five that stay green
  are the untrusted author's, the unknown board, the reason-less result, the record with nothing set and the repo-file
  test, which are true of the stub too); three of the five new loop-page tests (the launch value and the `run.guard`
  read left out). Not seen red: the schema, committed-schema and owner round-trip tests (they were written with the
  types) and the view and Playwright specs.
- Checks run: `cargo build --workspace`, `cargo nextest run --workspace`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `cargo fmt --all --check`, `pnpm test` (including the Playwright suite), `pnpm typecheck`,
  `pnpm --filter @collide/app build`, `pnpm build:packs`, `pnpm check`. The results are in the report that came with
  this build.

### Decisions for the owner

- Wire spelling: `contained` and `ask_everything`, snake case, as the item says.
- Key name: `run.guard_mode`, a new `run` root (`collide_roots` lists it, so a pack may not be named `run`).
- A value that is not one of the two words, in the user's file or the board's, refuses the start with a message naming
  the key and the words, rather than falling back to `contained`: a guard that fails open is the wrong default.
- A re-prompt keeps the guard its run had; it does not read the files again.
- A run started from a file (`collide run <file>`) records the user's default only: it has no board value and no
  launch value yet.
- If the daemon cannot answer `run.guard` (a bad value in the user's file, say), the page keeps working: the field shows
  `contained` and claims no source, and a launch still goes to the daemon, which refuses it in its own words.
- The Settings page shows the key by its name, as any key it has no display name for; no display name was added.
- The `ConfigFile` schema does not carry the `enum` (the registry's per-key schema does), so the file's own schema
  stays one shape for every key.

### Not done, by design

- Feeding `author_untrusted` from the task's author: it is `false` everywhere until Stage 6c has the signal. No source
  is invented.
- Any change to what a run does under `ask_everything` (dropping `allow: ["Bash"]` and the sandbox's auto-allow, and
  the snapshot): `ts-0249-zx`.
- Presence and flags in the `run.guard` result: `ts-0251-fc` and `ts-0256-jw`.
- Embedding the result in `run.preview`: Stage 8.
