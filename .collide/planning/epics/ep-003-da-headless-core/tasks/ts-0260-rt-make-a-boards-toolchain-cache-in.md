---
id: ts-0260-rt
kind: task
status: ready
title: "Make a board's toolchain cache in the background"
owners: []
links:
  - { type: blocked-by, to: ts-0257-gs }
---

## Goal

A board's private toolchain cache (`ts-0257-gs`) is made inside `run.start`, and the daemon answers one connection's
requests one at a time. So the board's first contained run holds the window's other calls until the clone ends: the
pnpm store took 143 s in `ts-0243-zv` (measured), about 2.5 minutes with the cargo registry. The owner chose
(2026-12-04): make the cache in the background. The clone still starts at the board's first contained run; that
run waits for it, and nothing else does.

## Success criteria

- **`run.start` answers at once.** It does not wait for the clone. The run is recorded and the clone goes on in
  the background; the run's first phase starts when its cache is ready.
- **The window is never held.** While a clone runs, every other request on the same connection, and on others, is
  answered as it is with no clone running.
- **The run says why it waits.** While it waits, the run record carries plain words, such as "Making this board's
  toolchain cache: once per board, a few minutes". Use a slot the Loop page already shows for a run (its state or
  its problems line). If no such slot exists, do not design one: say so under Decisions.
- **One clone per board.** A second run of the same board that starts during the clone waits on the same clone; it
  never starts a second. Runs of other boards are not held by it.
- **No half-made cache.** The clone lands under a temporary name beside the cache folder and is renamed into place
  when it is whole. A daemon that stops mid-clone leaves no folder that `ensure` would keep as made; the next run
  starts the clone again. A temporary folder left by a stop is deleted by its exact path before the next clone.
- **The guards still hold.** The disk guard (`Before::Cache`) is read before the clone starts; a pause leaves the run
  paused as today. A clone that fails leaves that folder empty, as today. Stopping a run while it waits ends the
  wait; the clone itself may finish and is kept for the next run.
- **Restart.** A run that was waiting when the daemon stopped is not lost: after the restart it starts or waits
  for the clone again, or shows a pause with Resume. Which of the two fits the run's restart path is an item
  decision; say which under Decisions.

## Tests

Write these first, with a `CloneTree` test double that blocks until the test lets it go (no real clone, no sleep):

- `run.start` returns while the clone is held; a `board.list` (or any other request) on the same connection is
  answered while it is held.
- The run's record shows the waiting words while held, and the first phase starts after release.
- Two runs of one board during a held clone: one `clone_tree` call; both start after release.
- A run of another board starts while the first board's clone is held.
- A clone that fails: the folder is empty and the run goes on, as today.
- No half-made cache: a clone stopped before the rename leaves no cache folder; the next start clones again and
  deletes the stale temporary folder by its path.
- Stopping a waiting run ends its wait; the clone's result is kept.
- The disk guard's pause before a clone, as in `ts-0257-gs`'s tests.

## Notes

- IMPLEMENTATION_PLAN.md: open question 24's answer ("at the board's first contained run") and Stage 3e's cache
  criterion. Owner, 2026-12-04, on `ts-0257-gs`'s review finding: in the background.
- Area: `host/src/toolchain_cache.rs`, `host/src/file_run.rs` (`FileRuns::board_cache`, `launch`,
  `start_attempt`), `host/src/daemon.rs`. No new dependency. No new UI: the words go in a slot the page already has.
- The finding was read from the code with `ts-0243-zv`'s measured time; it was not run end to end. Test it with the
  blocking double first, to see the hold before fixing it.
