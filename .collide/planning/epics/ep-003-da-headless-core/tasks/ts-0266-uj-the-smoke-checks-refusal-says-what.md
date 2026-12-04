---
id: ts-0266-uj
kind: task
status: ready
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
