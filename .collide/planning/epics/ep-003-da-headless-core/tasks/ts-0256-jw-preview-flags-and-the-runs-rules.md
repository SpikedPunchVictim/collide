---
id: ts-0256-jw
kind: task
status: ready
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
