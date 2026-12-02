---
id: ts-0246-ft
kind: task
status: ready
title: "The guard mode: contained or ask everything"
owners: []
links:
  - { type: blocked-by, to: ts-0245-bz }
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
