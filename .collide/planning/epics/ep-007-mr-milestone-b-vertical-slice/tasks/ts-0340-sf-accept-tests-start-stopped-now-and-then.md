---
id: ts-0340-sf
kind: task
status: done
title: "Host tests: a run in the accept tests now and then ends Stopped at its start"
owners: []
links: []
---
## Goal

Find why the first few `accept::` tests of a run sometimes wait 30 s and fail with "the run stayed Stopped"
(`host/tests/adapters/claude/quick_run.rs`, `wait_state`), and fix the cause, not the wait.

## Success criteria

- The reason the run stopped is known and in this item.
- `cargo nextest run -p collide-host --test claude_adapter -E 'test(accept::)'` passes 10 times in a row on a loaded
  machine.

## Tests

- The loop above.

## Notes

- Measured on 2026-12-22 at load 20 to 26: three runs of `b57a17d1` and three of the tree with the lint and stale-test
  fixes, alternating. Both failed this way in two of three, one to five tests at a time, never the same set.
- Also once under that load, and then not in five runs alone: `stop`'s
  `a_stop_leaves_zero_processes_of_a_hostile_tree_found_by_the_marker_alone`.

### Built (2026-12-22)

- **Cause:** the first message to a phase had the reply deadline of a running shim (5 s; 1.5 s in the tests), but a
  shim starts the agent before it answers, and in the failure caught that took 1.57 s. The daemon gave up on the run.
- `PhaseOptions::start_wait` (30 s): how long a shim this daemon started has for its first answer. Later requests keep
  `reply_wait`.
- **A second fault it hid:** such a run was recorded `failed` with its reason, and then `stopped` when its phase ended,
  so the person read "The run was stopped". `on_phase_end` now leaves a run that is already final as it is.
- Test: `quick_run::a_run_whose_agent_was_never_told_its_task_failed_at_its_start_and_was_not_stopped`, seen to fail
  without the second fix. The `accept::` loop passed 10 of 10 at load 15 to 23.
- The re-prompt tests compared the seconds left on a prompt cache, as the accept tests had; they no longer do.

### Remaining

- `pause::a_child_that_ends_its_turn_on_interrupt_ends_stopped_with_no_signal_sent` takes any orphan process that
  another program starts during the test for one of the run's. It failed in two of two runs beside other suites and
  passed five of five alone.
