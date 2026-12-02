---
id: ts-0245-bz
kind: task
status: ready
title: "The hook program that enforces the never-list"
owners: []
links:
  - { type: blocked-by, to: ts-0244-wb }
  - { type: blocked-by, to: ts-0243-zv }
---

## Goal

The program Claude runs as the snapshot's `PreToolUse` hook, built on `ts-0244-wb`'s word match. It reads Claude's hook
input on stdin, answers on stdout and by exit code, and talks to nothing else: not the daemon, not the network, not
the repository. It answers while the daemon is down (Stage 3e, "Collide's never-list hook"). It fails closed: when
its input cannot be read, the call is refused. `ts-0249-zx` puts its path into the snapshot's settings.

The program is a small third binary in `host/` (`collide-guard`, `[[bin]]` beside `collide` and `collide-daemon`),
because it starts without the CLI's argument tree or the daemon client and cannot reach either by accident
(coordinator's decision, 2026-12-02; a hidden subcommand of `collide` was the alternative).

## Success criteria

- The hook input is parsed from stdin as Claude gives it (`tool_name`, `tool_input.command`, and the other fields
  ignored). The builder takes the shape from Claude's hook documentation as the repo already records it, and from
  S15 R3's recorded hook runs in `paid.md`. The program writes no file and opens no socket.
- For `Bash` calls, it runs `ts-0244-wb`'s match. A denial answers in the form Claude honours as a deny (S15 R3
  measured `permissionDecision: deny` beating a user hook's rewrite and a user allow, 3 of 3), with the refusal
  message of 0.3 as the reason. A call it allows prints nothing and exits 0, so it does not grant an allow that
  would skip an ask (R3x). For any other tool it exits 0 with nothing.
- Fail closed. Input that is not JSON, or a missing `command`, is refused. (`ts-0244-wb` returns a verdict for every
  command, an unparseable one included.) The refusal message ends with a fixed machine-readable token naming the
  entry, which `ts-0252-zh` reads back into the record. A panic ends the process with the code Claude reads as a block,
  not as success: the program sets a panic hook that exits with that code.
- The failure forms outside the program (missing, crash, hang) are Claude's to refuse, with `"onFailure": "block"`
  on the hook entry. `ts-0243-zv` measured it on Claude Code 2.1.334: without the key all three let the Bash call
  through; with it all three refused the call. `ts-0249-zx` writes the key on the entry and adds it to the vendored
  schema, whose `hookCommand` takes no other keys today. Inside the program, its exit code is the guard.
- The program answers in under the hook's timeout with the daemon down: a test runs it with no daemon, no
  `HOME` and an empty environment (the repo's `tests-env-clear-binary` rule: `env_clear` and a temporary home).
- The program has no dependency outside the workspace's existing set. It does not link the daemon client.

## Tests

Write these first, in `host/tests/`, as process tests of the built binary with a cleared environment and a temporary
home (the pattern of `host/tests/real_tree.rs`'s guard, and the other collide-binary tests):

- A `git push` Bash input is denied: stdout holds the deny with the message, the exit code is the documented one.
- `git commit -m "fix push"` is allowed: stdout is empty, exit 0.
- A non-Bash tool input (`Read`) is allowed.
- Input that is not JSON, empty stdin, and JSON with no `command` are each refused.
- The panic hook, tested as a unit: a function that panics under it ends the process with the block code. No
  test-only switch is added to the binary to force one.
- With no daemon socket and no `HOME`, a denial is still produced within one second.
- One test reads Claude's schema fixture (`host/tests/adapters/claude/fixtures/claude-code-settings.schema.json`) to
  confirm the hook entry's shape `{ type: command, command, timeout }` is one the schema accepts, if `ts-0249-zx` has
  not landed yet. Otherwise `ts-0249-zx` covers it.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "Collide's never-list hook" and the criterion "With the hook's program removed,
  a run's Bash calls are refused, not run, or the stage stopped for the owner"; 0.3, How a Claude run is guarded;
  open question 35. S14 design's Q2 (`onFailure`) is answered by `ts-0243-zv`'s Results ("Hook fails closed").
- S15 R3: a snapshot hook's `deny` beats a user hook's rewrite and a user `allow`, 3 of 3. R3x: the user's hook
  returned `allow` exactly when the repo held a project allow rule, so this program never prints an allow.
- Hooks run in the `claude` process, outside Claude's sandbox. The program is therefore trusted code and must not
  read anything it does not need.
- The criterion "with the hook's program removed" was measured over real Claude in `ts-0243-zv`, with
  `onFailure: "block"`; here the test is the program's own failure behaviour.
- Area: `host` (the binary) and its tests. `ts-0244-wb` is the only `core` code it uses.
