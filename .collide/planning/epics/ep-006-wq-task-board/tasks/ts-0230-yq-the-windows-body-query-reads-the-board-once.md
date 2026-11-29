---
id: ts-0230-yq
kind: task
status: done
title: "The window's body query reads the board once"
owners: []
links:
  - { type: blocked-by, to: ts-0229-ma }
---

## Goal

The window answers a `query` for the bodies of up to `MAX_BODY_IDS` tasks (`app/src/ui/page.ts`) well within its
10 s, on a board of any size. In `ts-0228-dw` it timed out twice for 12 bodies: `readBodies` (`app/src/ui/serve.ts`)
sends one `task.get` per id, the daemon serves them one at a time, and the plan pack's `get`
(`packs/plan/src/provider.ts`) scans the whole board for each, about 650 ms on the 12-task fixture in a debug build.

## Success criteria

- One scan of the board serves all the bodies of one query.
- A body is never older than its file: a get after an edit reads the edit.
- On the 12-task fixture, 12 bodies answer within 2 s in a debug build, and the time is recorded here with the time
  on a board of 200 tasks.

## Tests

- A query for 20 bodies makes one scan (a counting provider or pack test).
- A body edited between two gets comes back edited.

## Notes

- The builder measures first, then picks the smallest change that meets the criteria: a `task.get` for many ids
  with one provider call, a scan the pack keeps until the board changes, or bodies from the list the daemon holds.
  A protocol change touches `core/src/owner.rs` and its schemas.
- Why the daemon served the 12 calls one at a time is measured and written down, whichever change is made.

### Measured

Before any change, on this Mac, debug build, 12 `task.get` one after another through a daemon over the real plan
pack (a throwaway test rig, removed):

| Board | 12 `task.get`, three runs | One `task.get` |
|---|---|---|
| 12 tasks | 11.1 s, 9.9 s, 8.4 s | 570 to 1220 ms |
| 200 tasks | 9.0 s, 8.4 s, 8.5 s | 530 to 1060 ms |

The size of the board changes nothing, so the scan is not the cost. One `task.get` on the 12-task board, split by
timers in the daemon (removed):

| Step | Time |
|---|---|
| `source_of` before the provider's `get`: loads the board's line | 185 to 260 ms |
| the provider's `get` (scan, `toTask`, and git for the named checkout) | 24 to 35 ms |
| `ops_of`: `source_of` again | about 200 ms |
| `views_holding`: `loaded_views`, which loads the line again | 190 to 220 ms |
| runs, corpus, counts | under 5 ms |

The line load (`Lines::for_sources`) is about 50 ms in `checkout_of`, 25 in `line_commit`, 20 in `open`, 140 in
`load_line` and 30 in `state_of`. It runs three times in each `task.get`.

At the pack alone, no daemon, `get` on the same boards:

| Board | One `get` | 12 `get` at once | Of one `get` |
|---|---|---|---|
| 12 tasks | 3 to 4.5 ms | 17 ms | `scanEpics` 3.3 ms; `git worktree list` 15 ms when a checkout is named |
| 200 tasks | 32 to 37 ms | 185 ms | `scanEpics` 22 ms (read and parse 26 ms); `toTask` for all 0.4 ms |

After the change:

| Board | One `task.bodies` of 12 ids, through the daemon, three runs |
|---|---|
| 12 tasks | 308, 216, 218 ms |
| 200 tasks | 329, 225, 215 ms |

Those files were written seconds before, so the pack read them again for each id (see `RACY_MS`). At the pack alone,
with settled files, the first `get` costs one scan (6 ms on 12 tasks, 46 to 54 ms on 200) and each later one 0.2 to
1.2 ms; 12 at once take 1.6 and 14.6 ms. A named checkout no longer runs git for those.

### Why the 12 calls were served one at a time

Two causes, found in the code and seen in the timers.

- The daemon reads one owner connection in order and answers each request before it reads the next: `converse`
  calls `answer` and writes the response, then reads the next line. The window has one owner connection, so its 12
  `task.get` are 12 requests in a queue, whatever `Promise.all` does. The pack host is not a second queue: a
  `task.get` is one provider call, and the daemon waits for it.
- Each `task.get` then costs about 650 ms of its own, mostly three loads of the board's line in a debug build, not
  the provider's scan.

### Built

- `core/src/owner/task.rs`: `TaskBodiesParams`, `TaskBody`, `TaskBodiesResult` and `TASK_BODIES_MAX` (20, as
  `MAX_BODY_IDS`; 20 bodies of at most 256 KiB fit the 8 MiB line). `core/src/owner.rs`: method `task.bodies`.
  `core/src/schema.rs`: the three types. `pnpm gen` wrote the schemas and the SDK types.
- `host/src/daemon.rs`: `task_get` is split. `read_task` finds the task (corpus entry, source, former keys) and is
  the old code as it was; `StartedSources` starts each source once for a request and keeps a failure. `task_get`
  calls `read_task` and does the rest as before. New `task_bodies` calls `read_task` for each id with one
  `StartedSources`, and answers one entry per id in order. `defaults_serves` names `TaskBodies`; each id is checked
  for the defaults rule as `task.get` checks it.
- `app/src/owner/methods.ts`: `task.bodies`. `app/src/ui/serve.ts` `readBodies`: one `task.bodies` in place of one
  `task.get` for each id.
- `packs/plan/src/trace.ts` (new): `startTrace` stamps each folder and file a scan reads, before it reads it
  (inode, size, modified and changed time, in nanoseconds); `unchanged` stamps them again. A path changed less than
  `RACY_MS` (2 s) before it was stamped is never taken as unchanged. `packs/plan/src/scan.ts`: `readEpicFiles` and
  `scanEpics` take an optional `trace`. `packs/plan/src/provider.ts`: `scanForGet` keeps the last scan of `get`, with
  its trace, while nothing it read has changed, and while it runs (so `get`s that arrive during it wait for it).
  `initialize` drops it. `list` and `watch` still scan each time. `WatchOptions.now`
  (`packs/plan/src/watch.ts`): the clock for a test.
- Tests. `packs/plan/test/get-reuse.test.ts`: `20 bodies asked at once make one scan` and `20 bodies asked one after
  another make one scan` (seen red at runtime: 20 scans); `a file changed within the last two seconds is read again by
  each get`; `a body edited between two gets comes back edited`, `an edit of the same size, with the old modified time
  put back, comes back edited`, `a file added between two gets is found`, `a file removed between two gets is gone`,
  `a board that was not there, then is, is read` (seen red at runtime with `unchanged` stubbed to return true).
  `host/tests/daemon_plan_task_bodies.rs`:
  `the_bodies_come_back_in_the_order_asked_and_an_id_that_names_nothing_has_none`,
  `each_body_is_the_one_task_get_gives_for_the_same_id`, `a_body_edited_between_two_calls_comes_back_edited`,
  `no_ids_is_an_empty_answer_and_too_many_are_refused`, `a_board_the_daemon_does_not_have_is_not_found`;
  `host/tests/daemon_defaults.rs`: `defaults_read_the_bodies_of_scratch_tasks_and_refuse_a_source_they_do_not_read`;
  all but the not-found test seen red at runtime against a `task.bodies` that gave no body.
  `core/tests/owner_protocol.rs`: a `task.bodies` row in the method table.
  `app/test/ui-tools-query-scale.test.ts`: the body tests read with one `task.bodies` (seen red: method not found).
- Review fix: `stampOf` also stamps a link's target. The scan lists a root folder (`epics/`, a spike root) through
  a link, and the link's own stamp stays the same when a folder is added in its target. Test: `an epic folder added
  under an epics folder that is a link is found` (seen red at runtime: no body).

### Decisions for the owner

- **A new method, `task.bodies`, and a pack cache; not the provider contract.** The measure showed that a cache in
  the pack (option 1) is not enough: the pack's `get` is 3 to 35 ms and the daemon's 650 ms is the line load, three
  times in each `task.get`. 12 bodies through `task.get` stay near 8 s with any pack. So the change is two small ones:
  the daemon reads many bodies in one call (option 2, without touching the provider contract: the daemon still calls
  the pack's `get` for each id), and the pack keeps its scan so those calls cost one scan (option 1). Option 3 (git)
  was not needed: git is 15 ms of one `get` and the cache skips it.
  Alternative: put `ids` into `task.get`. Its result is one task's drawer (runs, ops, views, copies), so a list of
  those is the wrong shape. Alternative: a provider `get` with many ids, which changes every pack. Recommend what is
  built.
- **The scan is reused for `get` only, by stamps, with a racy window.** The stamp is cheap (one `lstat` for each
  folder and file, 1 ms for 200 tasks) and sure: the change time cannot be set back, so an edit with the same size and
  the old modified time still shows. A change younger than 2 s is read again, as git does for its index, because the
  file system's clock ticks slowly. The cost: a board that was edited in the last 2 s gets a scan for each `get`.
  Alternative: key the scan by the files' content hash, which reads every file and saves nothing. Alternative: also
  reuse it in `list`; not done, since `watch` depends on `list` being a fresh read.
- **`task.bodies` fails whole when a source fails**, as the 12 `task.get` did (the first failure rejected
  `Promise.all`). The window words it the same way ("a body could not be read: ...").
- **The cap, 20, is in the daemon too.** A larger one could not fit the 8 MiB line with 256 KiB bodies. More than 20
  is `INVALID_PARAMS`.
- **Plan text to add** (0.2, `query`): "The window reads the bodies of a `query` with one `task.bodies`, up to 20 ids;
  the daemon starts each source once for them." And in the owner methods list: "`task.bodies` {board, ids} ->
  {bodies: [{id, body?}]}".

### Not done, by design

- The drawer's own `task.get` still takes about 650 ms in a debug build: it loads the line three times (`source_of`
  for the task, `ops_of`, `views_holding`). Passing the first `Source` to `ops_of` would save about 200 ms; caching a
  loaded line by its commit and the user's files would save more, but touches trust and needs its own item. No item
  exists yet; propose one, "The drawer's `task.get` loads the board's line once".
- `list` and `watch` read the whole board each time, as before.
- A released (non-debug) build was not measured; the line load is mostly debug-build time.
- A worktree that `git worktree remove` takes away while a scan of it is held: its files are gone, so the stamps
  change and the next `get` fails as it did. A worktree pruned from git's list with its folder left would still be
  answered from the held scan until a file in it changes.
