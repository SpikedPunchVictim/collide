---
id: ts-0266-uj
kind: task
status: done
title: "The smoke check's refusal says what Claude said"
owners: []
links:
  - { type: blocked-by, to: ts-0265-kd }
---

## Goal

A Claude outside the tested range gets a one-turn smoke check before its first phase. In `ts-0259-tq` (2026-12-04,
Claude 2.1.337, a daemon started with no `USER`) the check failed and the run was refused with:

`Claude 2.1.337 is outside the tested range 2.1.323 to 2.1.332, and its smoke check failed: the turn ended with
Error { status: None }, not `end_turn``

Claude's own `result` line said `Not logged in · Please run /login`, the one line that says what to do, and the
refusal left it out. It also shows a Rust debug form to the person.

## Success criteria

- When the smoke check fails and the stream's `result` line had text, the reason ends with that text, on one line,
  cut to 200 characters, after the words "Claude said:".
- A turn that ended with an error reads in plain words ("the turn ended with an error", with the status when there is
  one), never the debug form.
- The reason reaches `run.start`'s refusal and the daemon's log as today.

## Tests

Write first, with the fake `claude` the version tests use: a fake that prints a `result` line with `is_error: true`
and `result: "Not logged in · Please run /login"` fails the check, and the reason holds "Claude said: Not logged in"
and not `Error {`.

## Notes

- `smoke_check_within` and `shape_problem` in `host/src/adapters/claude/version.rs`; the `FinalReport` event
  carries the result's text.

### Built

- `host/src/adapters/claude/version.rs`: `smoke_check_within` now ends a failed reason with `said_note(&run.stdout)`,
  which is `. Claude said: <text>` for the text of the stream's last `result` line. The text is one line (any run of
  whitespace becomes one space) and cut to `SAID_LIMIT` (200) characters, counted as characters. It is empty when
  the line has no text. `describe_end` gives every `TurnEndReason` in plain words ("the turn ended with an error",
  with " (status N)" when there is one), and `shape_problem` uses it in place of `{reason:?}`. The words "not
  `end_turn`" stay, so the older test still reads.
- The text is read from the raw stdout, not from a `FinalReport` event: the session gives no `FinalReport` for an
  error result (`ClaudeSession`, the `result` row of its table), and the failing case is an error result.
- Tests in `host/tests/adapters/claude/version.rs`, each with a fake `claude` script that prints one `result` line:
  - `an_error_result_with_text_fails_with_what_claude_said_and_no_debug_form`
  - `an_error_result_with_a_status_names_the_status_in_plain_words`
  - `what_claude_said_is_one_line_cut_at_200_characters_on_a_character_boundary`
- Seen red at runtime against the code before the change: all three (they failed on the old `Error { status: ... }`
  text and on the missing "Claude said:").
- No wire change: `claude_versions.rs` and `run_cli.rs` carry the reason as before.

### Decisions for the owner

- Where the text comes from. The item says `FinalReport`; an error result gives none, so I read the `result` line of
  the raw stdout. Alternative: let the session give a `FinalReport` for an error result. That changes what a phase
  sees and the report it keeps. Recommend the stdout read: it is local to the smoke check.
- Placement. "Claude said:" comes after the stderr note, so the reason ends with Claude's words. Recommend as built.
- Cut. At 200 characters, with no ellipsis. Recommend as built.

### Not done, by design

- Nothing left. The real check (`ts-0259-tq`) is the owner's and was not run.
