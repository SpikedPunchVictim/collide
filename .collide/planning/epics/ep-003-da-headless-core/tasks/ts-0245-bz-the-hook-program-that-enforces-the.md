---
id: ts-0245-bz
kind: task
status: done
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

### Built

- **`host/src/guard_hook.rs`** (new, `pub mod` in `host/src/lib.rs`): the program's logic, so tests and `ts-0252-zh`
  can name it. `answer(input) -> Option<String>` (`None` allows; `Some` is the deny JSON), `run(stdin, stdout) ->
  i32`, `install_panic_hook()`, `BLOCK_EXIT_CODE` (2), `rule_token(rule)` and `rule_in(message)` for the token,
  `GUARD_BIN` and `guard_beside(exe)` for the path.
- **`host/src/bin/collide-guard.rs`** (new) and a `[[bin]]` in `host/Cargo.toml`: installs the panic hook, calls `run`
  on stdin and stdout, exits with its code. It reads no file and opens no socket. It uses `collide_core::never_list`
  and `serde_json`, both already in `host`; no new dependency. It calls nothing of the daemon client.
- **The answers.** A `Bash` call the match denies: stdout is
  `{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":...}}`
  and the exit code is 0 (Claude reads JSON on exit 0 only). The reason is 0.3's refusal message plus the token
  `[collide-rule: <entry>]` at its end, the entry as the table writes it (`git push`, `gh * create`). An allowed call
  prints nothing and exits 0. Any other tool is allowed without reading its input.
- **Fail closed.** Not a JSON object (empty, text, bad UTF-8, an array, `null`), a missing or non-string `tool_name`:
  deny with rule `hook-input`. A `Bash` call with no string `command`: deny with rule `hook-no-command`. A stdout
  that cannot be written, and a panic: exit 2. The panic hook writes one line to stderr and calls `exit(2)`.
- **Placement.** `collide` finds `collide-daemon` beside itself (`ensure_running_from_cli_kind` in
  `host/src/launch.rs`, inline). `collide-guard` is built by the same `[[bin]]` mechanism, so `cargo build` puts it
  in the same folder. I added `--bin collide-guard` to the three build lines that name the daemon:
  `app/browser/global-setup.ts`, `scripts/look.ts` and `scripts/look-app.ts`. The Tauri config bundles no daemon
  (the app finds it beside itself), so nothing there changed. `guard_beside(exe)` is the path helper for
  `ts-0249-zx`; the daemon had none, so this is new. It is not wired into the snapshot.
- **Where I took the contract from** (no network): the deny shape, `hookEventName`, and exit 0 for JSON: S15 R3 in
  `.collide/planning/spikes/sp-0012-oq-guardrail-questions/paid.md` and the recordings
  `host/tests/adapters/claude/fixtures/recordings/hook-deny-json.jsonl`. The input fields (`tool_name`,
  `tool_input.command`): the stream in the same record (`permission_denials` entries carry `tool_name` and
  `tool_input`) and `host/tests/adapters/claude/hooks.rs`; the other fields in my tests' sample input are Claude's
  documented ones as I knew them and the program ignores them. Exit code 2 as the block: `HOOK_BLOCK_EXIT_CODE`
  in `host/src/adapters/claude/session.rs`. `onFailure`: `ts-0243-zv` Results ("Hook fails closed").
- **Tests** (`host/tests/guard_hook.rs`, 20): the push denial with message and exit 0; the token at the end and its
  read-back (`rule_in`, also through `bash -c` and `gh pr create`); a commit that mentions push allowed with no output;
  `Read` and `Write` allowed (the second with a listed command in its input); extra fields ignored; not JSON, empty,
  not UTF-8, not an object, no `tool_name`, no `command` each refused with their rule; denial with no `HOME`, no
  `COLLIDE_DAEMON_ROOT` and no `PATH` inside the hook timeout; no file written; the panic hook; `guard_beside`;
  the entry `{ type, command, timeout }` against the vendored schema's `hookCommand`. Every process test uses
  `env_clear` and a temp root; children are killed and reaped by a `Drop`; every wait has a 20 s deadline.
- **Red at runtime.** I wrote the program before the tests (against the order in the brief), then ran the tests
  against two stubs. With `answer` stubbed to always allow, 11 of 21 failed (every denial and refusal test) and 10
  passed (the allow tests, which an allow-all stub cannot fail, plus the token, panic, path and schema tests). With
  `install_panic_hook` stubbed to do nothing, `a_panic_under_the_hook_ends_the_process_with_the_block_code` failed on
  `left: Some(101) right: Some(2)`. Both stubs are gone. The schema test did not go red: it reads a fixture and the
  entry is accepted today.
- **Panic test.** It runs the test binary itself in a child (`--exact`, with a marker variable the parent sets), where
  the test installs the hook and panics. The binary has no switch for a panic.

### Decisions for the owner

- **Deny on exit 0, not exit 2, for a refusal.** Exit 2 with stderr is Claude's other documented block, but S15 R3
  measured the JSON deny, and Claude shows its reason to the model. Exit 2 is kept for the cases where the program
  cannot give an answer (panic, stdout lost). Alternative: exit 2 everywhere. Recommendation: as built.
- **Two input rules named `hook-input` and `hook-no-command`.** The item says the token names the entry; an input
  refusal has no entry. `ts-0252-zh` will see these as `rule` values beside the entry names. Alternative: no token
  on input refusals. Recommendation: keep, so every hook denial in the record has a rule.
- **Token form `[collide-rule: <entry>]`.** `ts-0252-zh` reads it with `rule_in`. Alternative: a machine form
  (`collide-rule=git_push`). Recommendation: keep; the entry text is the name the table and the card already use.
- **A `tool_name` that is not `Bash` is allowed without a look, and a missing `tool_name` is refused.** The snapshot
  entry will have a `Bash` matcher (`ts-0249-zx`); this is the second wall if the matcher is ever widened.
- **The one-second criterion is checked at 10 s.** A test cannot hold 1 s on the gates' loaded machine (the brief asks
  for waits of at least 10 s). The program takes milliseconds; I ran it by hand under `env -i`. `ts-0249-zx` should
  write a `timeout` no lower than 10. Alternative: assert 1 s and accept a flake. Recommendation: as built.
- **No input size cap.** Claude's own process feeds it. A cap would need a rule of its own. Recommendation: none.
- **A read error on stdin is refused** as empty input (`hook-input`).

### Not done, by design

- The snapshot's hook entry, `"onFailure": "block"`, its `timeout`, the path in the settings and the schema's new
  key: `ts-0249-zx`. This item does not touch the schema fixture.
- The `GuardDecision` record that reads the token back from the stream: `ts-0252-zh`.
- Shipping `collide-guard` inside the app bundle: the app bundles no daemon either; whoever does it does both.
- No wire type, so no `pnpm gen`.
