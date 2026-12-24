---
id: ts-0543-rt
kind: task
status: done
title: "Retire the Tracks and Queue tabs"
owners: []
links:
  - { type: blocked-by, to: ts-0540-ov }
  - { type: blocked-by, to: ts-0542-wv }
---

## Goal

There is one place to watch a run and one to answer it. The two old tabs go once the Overview does all they did.

## Success criteria

- A table in this item names every control and state of Tracks and the Queue, and where each is now. None is dropped
  without the owner's word. A quick prompt and the running or finished filter (`ts-0532-rf`) are among them.
- The tabs are Tasks, Planning and Comms, and keys and links that led to the old tabs open the Overview on the same run
  or item.
- The two pages' code and the specs that only covered them are gone. The specs of the run flow go through the Overview.
- The agent's tools that name the `tracks` and `queue` surfaces still work, or refuse with what to call instead.
- Open items that say "Tracks" or "the Queue" as a page are read again and corrected.

## Tests

- Start, watch, answer and accept a run in the browser, by mouse and by keyboard, with no old tab.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b. `Queue` stays the word for what waits, and `queue.list` stays in the protocol.

### Built (2026-12-23)

- `app/src/runs/TracksPage.tsx` and `QueuePage.tsx` are gone. The tabs are Tasks, Planning and Comms, on keys 1, 4 and
  5. Keys 2 and 3, which showed the old tabs, and every link to them show the Overview, as key 0 does.
- With no run to show, the first thing that waits opens by itself.
- `Queue` stays the word for what waits, and `app/src/loop/Queue.tsx` still draws the cards.
- The agent's `open` takes `queue` as before. `tracks` is refused, and the refusal says that runs are on the Overview.

| Was on Tracks | Now |
|---|---|
| The list of runs, newest first | The list at the left, by project, with what waits first |
| All, Running and Finished, with counts, kept while the app is open | The page's header |
| "No run is going" and "Show all runs" | Said in each project's section; All is in the header |
| A run's bar of steps in every row, a step opens it | The bar of the run that is picked; a row says its state |
| The task's id, which opened its drawer | "Open the task", over the page |
| Workflow, round, state, what waits, time, spend and its meter | The run's bar, and in short its row |
| New quick prompt | The page's header, and it names the project it starts in |
| Claude's version in use and the newest one | The page's header |
| Stop run | Beside the run's title |
| Answer in Queue | Not needed: the answers are over the run |
| The run's card, checkpoints and Rewind, phases, output, terminal, hosts and Revoke | The run's detail, in its views |
| Connection lost, a failed read, a refusal with Dismiss, what an answer did | The same messages |
| "No runs on this board yet", with Open Tasks and New quick prompt | "Nothing has run yet", with the same two buttons |

| Was in the Queue | Now |
|---|---|
| How many items wait | The Overview's button on every page, the header, and each project |
| The followed run's item with its answers | Over the run that is picked |
| Other runs' requests, answered in the list | Pick the run. After an answer the page goes on to what has waited longest |
| Items with no run: source and status checks, confirmations | Listed under their project, and opened at the right |
| What an answer did, where its card stood | A message over the page's right side |
| Loading, not read, not trusted, and clear | The same states; "clear" is said only after a read |
| "Opening the run…" | Gone: a picked run opens in place. A failure says why |
