---
id: ts-0507-dw
kind: task
status: done
title: "Record a status change once, also on a busy machine"
owners: []
links: []
---

## Goal

One change of a task's status is recorded once. On a loaded machine it was sometimes recorded twice: `dropped, dropped`
after one discard (measured 2026-12-23, 2 of 1,603 tests, passed on every later run).

## Success criteria

- A write Collide makes and the watcher's report of it give one `task.changed` event, whichever comes first, and also
  when the watcher reports the write twice.
- A change by someone else, right after Collide's own, is still recorded.

## Tests

- Host: a fake provider that reports the write before it answers, after it, and twice; then another's change.
- `discard_moves_the_task_to_dropped_and_the_item_leaves_the_queue` and
  `a_run_that_will_not_start_leaves_its_task_ready`, repeated under load.

## Notes

- Suspected, not proven: `changed` in `host/src/corpus_service.rs` skips the echo of an own write by finding it in
  `written` and taking it out, so it skips one report only, and only one that comes after the write was noted.

### Built (2026-12-23)

- `changed` in `host/src/corpus_service.rs` skips a report that moves a task to the state and version the board already
  holds. A report with no move passes: what a plan task derives from others changes while its version does not.
- That was two faults with one result: a write the watcher reported twice, and a change a listing found before the
  watcher reported it. Each has a test in `host/tests/daemon_corpus.rs` that failed before the fix.
- A change by someone else back to the version Collide wrote is still recorded.

### Remaining

- A change that leaves the status alone, such as a new title, may still be recorded twice.
- Which of the two happened on 2026-12-23 is not known: the failure was not made again on purpose.
