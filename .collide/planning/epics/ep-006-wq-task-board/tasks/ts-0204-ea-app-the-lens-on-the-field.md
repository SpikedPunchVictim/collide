---
id: ts-0204-ea
kind: task
status: done
title: "App: the lens on the Tasks page, Save snapshot and Snapshots"
owners: []
links:
  - { type: blocked-by, to: ts-0203-xn }
---

## Goal

An agent's `show_groups` draws a lens on the Tasks page: its groups as columns, each with its reason, and the rest
dimmed or hidden. A lens is saved only as a snapshot, a personal file, and the view menu lists snapshots to open again.

What exists.
- The reducer's lens (`app/src/ui/state.ts` `Lens`, `LensGroup`; `ts-0042-vn`) and `LensBanner.tsx`.
- The ask box and the chip of a `show_groups` change (`ts-0203-xn`); the Tasks page and its view menu (`ts-0181-ft`).
- Personal views in the person's board folder (`UserScope::board_dir`; `task.save_view`). No snapshot store.
- The mock: `lensHtml`, `snapsHtml`, `saveSnap`, `snapModal`, `openSnap`; notes 48 and 51.

What this adds.
- The lens on the Tasks page (note 48): one column per group, its name and its reason under it, and a "Not grouped"
  column, dimmed for `rest: dim` and absent for `rest: hide`. The lens is stamped with its time, agent and model, and
  does not follow the corpus: a task that changes after it was made stays where it was put.
- A group can be selected as a whole; selecting launches nothing.
- Save snapshot on the chip: a name, then a personal file. Snapshots in the view menu (note 51): the list with
  each one's time and agent; opening one draws its lens again, marked with its time; one can be deleted.
- The daemon's snapshot methods: save, list, read and delete, over files in the person's board folder.

## Success criteria

- Over a fake owner: the columns, the reasons, "Not grouped" dimmed or hidden, and the stamp.
- A task changed after the lens was made stays in its group.
- Save snapshot writes one file under the person's board folder; Snapshots lists it; opening it draws the same
  groups; it survives a daemon restart.
- A snapshot name with a path separator, and text over 0.9's caps, are refused with plain text.
- A lens is never saved as a View: the chip of a `show_groups` change offers Save snapshot only.
- `pnpm test` and `cargo test --workspace` pass.

## Tests

Write these first.
- `app/test/`: the lens board, `rest` dim and hide, the stamp, a changed task, the selection, Save snapshot, the
  Snapshots menu.
- `host/tests/`: the four methods over a temp root; the file's place and shape; the refusals.
- `app/browser/`: a lens saved, the bridge's daemon restarted, the snapshot opened.
- The S6 ports: `agent.test.ts` "lens" (the Save snapshot half; "selectIds adds a group to the selection and does
  not launch anything"); `agent-ui.test.tsx` "lens on the Tasks page" (two tests).

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.11: A view and a lens are two things (a snapshot is "a personal file under the board's data directory").
  - Stage 6b: The Tasks page's tools (Save snapshot); Success Criteria (a lens saved only as a snapshot). Part L.
- Builds on `ts-0181-ft` (the Tasks page and the view menu), and names it.
- **Decision for the item, with a recommendation: where snapshots live.** Recommend `snapshots/<name>.json` in the
  person's board folder (`UserScope::board_dir`), beside personal views; it is never in a repo. Alternative: the
  daemon's data folder per board, beside pack data; it is not where the person's own board files are.
- **Decision for the item, with a recommendation: the methods.** Recommend `task.save_snapshot`, `task.snapshots`,
  `task.snapshot` and `task.delete_snapshot` in `core/src/owner/task.rs`, beside `task.save_view`. Alternative: a
  generic personal-file method; wider than needed.
- Area: `app/src/components/field/`, `app/src/ui/`, `core/src/owner/task.rs`, `host/src/` (a new snapshot module),
  the generated files, `app/test/`, `app/browser/`.
- Dependencies: none new.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test
  that runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to
  a temp root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. Keychain writes go through `MemorySecretStore` (`host/src/secret_store.rs`),
  never the login keychain. Browser tests run the installed Chrome with a temp profile (`app/browser/support/
  chrome.ts`), and the bridge's daemon on a temp root (`app/browser/support/world.ts`), with fake agents only. A test
  never stubs or bypasses a safety gate: the real-agent opt-in, the confinement probe, `env_clear`.
- Stage 6b item (revision 26 scope, split 2026-11-24). Items of Stage 6b run one at a time, in id order, because they
  share `app/`, `core`, `host` and the generated files. No builder runs `tauri build`.
- Nothing here runs a real `claude`, `opencode` or any model, or spends money.
- Owner decisions (2026-11-24): the owner took the recommendations at the split.

### Built

Daemon and wire:

- `core/src/owner/task.rs`: the lens types (`SnapshotLens`, `SnapshotGroup`, `SnapshotSource`, `LensRest`) and the
  parameters and results of the four methods (`TaskSaveSnapshotParams`, `TaskSnapshotsResult` with `SnapshotEntry`,
  `TaskSnapshotResult`, and so on), with 0.9's caps as constants (`MAX_LENS_TITLE` and the others). `core/src/owner.rs`
  has the four rows beside `TaskSaveView`; `core/src/schema.rs` registers the types; `pnpm gen` wrote `schemas/` and
  `packages/pack-sdk/src/generated/`.
- `host/src/snapshots.rs` (new): `check_snapshot_name`, `check_lens`, `save_snapshot`, `read_snapshot`,
  `list_snapshots`, `delete_snapshot`. A snapshot is `snapshots/<name>.json` in `UserScope::board_dir`, mode 0600,
  `{version, saved_at_ms, lens}`, written atomically. The name is the file stem. A link in the way, a file over 1 MB and
  a file that is not a snapshot are refused or listed in `problems`, never drawn.
- `host/src/daemon.rs`: `task_save_snapshot`, `task_snapshots`, `task_snapshot`, `task_delete_snapshot`. A run's agent
  may not save or delete. The four are not in `defaults_serves`, so defaults mode refuses them.

Window:

- `app/src/tasks/lens.ts` (`lensBoardOf`, `lensStamp`) and `app/src/tasks/LensBoard.tsx`: one column per group with its
  name, "Agent:" reason and count, "Not grouped" (dimmed for `dim`, absent for `hide`), the stamp, and "Select group".
  `TasksPage.tsx` and `useTasks.ts` carry the lens; the epic strip, lit line and layout switch give way to it.
- `app/src/ui/`: `Chip` holds its `lens`; new actions `user/ids_selected`, `user/ids_deselected`,
  `user/highlight_cleared`, `user/chip_dismissed`, `user/snapshot_opened`.
- `app/src/tasks/snapshots.ts` (name check, wire form both ways, the four calls, `snapshotLine`),
  `app/src/tasks/useSnapshots.ts`, the "Snapshots, yours" section of `app/src/tasks/ViewPicker.tsx` (open, delete with
  a question, files that could not be read, why the list failed).
- `app/src/ask/AskChip.tsx`, `SnapshotForm.tsx`, `AskChipSlot.tsx`, `chip.ts`: Save snapshot (a popover, the mock's
  words), Keep, Close the lens, Clear the marks, the groups and reasons on the chip, and the chip of an opened
  snapshot. A `show_groups` chip never offers Save as a view.
- `app/browser/support/world.ts`: `World.restart()` (the brief said the world could restart; it could not).

Tests (all green at the end; "red" = failed at runtime for the right reason against a stub or the old behaviour):

- `host/tests/snapshot_files.rs` (11 tests: file place and shape, list and open, overwrite, name refusals, caps,
  links, problems). Red: 4 with the checks stubbed to accept, 9 of 11 with save and list stubbed.
- `host/tests/daemon_corpus.rs`:
  `save_snapshot_writes_one_file_in_the_board_folder_and_it_lists_opens_and_survives_a_restart`,
  `a_snapshot_is_deleted_and_the_second_save_of_a_name_is_refused`,
  `a_bad_snapshot_name_or_text_over_the_caps_is_refused_in_plain_text_and_nothing_is_written`,
  `a_run_agent_may_not_save_or_delete_a_snapshot_but_reads_the_list`. Red: all 4. `daemon_defaults.rs` and
  `core/tests/owner_protocol.rs` list the new methods.
- `app/test/ui-lens.test.ts` (14; S6 ports of the Save snapshot half and "selectIds adds a group and does not launch
  anything"; red 14 of 16 before the reducer change), `field-lens.test.tsx` (17; red 15), `field-snapshots.test.ts`
  (22; red 22), `ask-chip-lens.test.tsx` (13; red 13), `field-snapshots-menu.test.tsx` (6; red 5), and
  `ui-reducer.test.ts` / `ask-ui.test.tsx` updated.
- `app/browser/fake-lens.spec.ts` (10; the two S6 "lens on the Tasks page" ports are its first and "Save snapshot keeps
  the groups ... Undo of the lens removes the lens board"; red 9 of 10 with the page's lens forced to none; the tenth,
  Keep and Clear the marks, is red at unit level in `ask-chip-lens.test.tsx`) and `bridge-lens.spec.ts` (one file,
  restart, same groups; red with the lens forced to none).

### Decisions for the owner

- **Name is the file stem, not stored in the file.** Recommend as built: a rename by hand cannot disagree with the
  file. Alternative: store `name` too and list by it.
- **Save snapshot is a popover, not the mock's modal.** Recommend the popover: Save as a view uses one, so the chip
  has one kind of form. Alternative: a modal as `snapModal` draws it.
- **Time.** The daemon stamps `saved_at_ms` (wall clock); the lens keeps the window's ISO `at`. Recommend both: one is
  when it was saved, the other when the agent made it.
- **"Select group" in place of the mock's "Add to Up next as a group".** Up next is Stage 11. Recommend the plain
  selection now; it launches nothing. Alternative: hide the button until Stage 11.
- **A lens shows only when the Tasks page's scope matches** (as the sort and the marks do). A lens made under one view
  is not drawn under another. Alternative: draw it on any Tasks view; it could then hide tasks the view filters out.
- **Opening a snapshot is a person's act: no Undo.** Close the lens ends it. Alternative: Undo that clears it.
- **A task the lens names that the board no longer has** is counted in a note under its group, not drawn. A task made
  after the lens is in "Not grouped" (the agent did not place it).
- **Unreadable files** in the snapshots folder are named in `problems` and shown as plain lines in the menu.
- **Defaults mode refuses all four methods**, so the menu shows "Snapshots could not be read: ..." there. Alternative:
  serve the three reads in defaults mode (they only read the person's own files).
- **Plan text proposal** for Stage 6b's wording: "A snapshot is a personal file, `snapshots/<name>.json` in the board's
  folder of the person's settings, never a view and never in a repo."
- Review (2026-11-28): the recommendations above are taken, defaults mode included: the four methods stay refused
  there, as personal views are set aside, and the menu says why. The proposed Stage 6b sentence goes in the next plan
  revision. `World.restart()` is new here; the brief said it existed.

### Not done, by design

- Add to Up next as a group: Stage 11, with Up next.
- Opening a snapshot from the outside (`open` tool or a link): not asked.
- Sharing a snapshot with the team: personal only by the item's own decision.
- Renaming a snapshot: delete and save again.
- Snapshots on surfaces other than the Tasks page: `show_groups` supports the Tasks page only (ts-0202-ab).
