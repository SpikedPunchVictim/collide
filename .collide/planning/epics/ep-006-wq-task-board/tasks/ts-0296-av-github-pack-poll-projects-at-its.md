---
id: ts-0296-av
kind: task
status: done
title: "GitHub pack: poll Projects at its own interval"
owners: []
links:
  - { type: blocked-by, to: ts-0295-yc }
---

## Goal

Changes made on a Projects board reach Collide without a restart: the pack polls each named project at an interval a
setting can change, and tells `task.changed` and `task.removed` as it does for Issues.

What exists. `packs/github/src/watch.ts` `createWatcher`: a poll with ETag and `since` per repo, a periodic full
reconcile, pacing below `LOW_WATER` (50) remaining, cause `rate_limit` at zero, a `seed` after `list`, a `note` after
the pack's own write, a generation guard that drops a pass that began before a `list`, a stored `last-reconcile`
time. `changes.ts` `diffOf` compares known tasks with read ones. Settings in `provider.ts`: `pollSeconds` (default 30,
at least 1), `reconcileSeconds` (default 3600, at least 5), `closedDays`. `ts-0295-yc` reads project items into tasks.

What this adds (plan: Stage 6c, fifth bullet; 0.10, adapter table: "GraphQL at a measured interval").
- A project pass in the watcher: every `projectsPollSeconds` it reads each named project in full, as `list` does,
  and tells what changed with `diffOf` and what is gone as `task.removed` (cause `deleted`). GraphQL has no ETag
  and no `since` (inferred, to check in the owner's live run), so a poll costs a full read: that is why the interval
  is its own setting and why `ts-0302-kg` measures it.
- The setting `projectsPollSeconds`: a whole number of at least 1, declared in the pack's manifest beside
  `pollSeconds`, read at `initialize`. The default is the placeholder 30, the same as `pollSeconds`, until the
  owner's measurement in `ts-0302-kg` replaces it (no number here is measured; Decision 2). Changing the setting
  restarts the pack as any pack setting does.
- A project pass runs on its own interval, apart from the repo pass, under the same generation guard, with the same
  `seed` and `note`: a `list` seeds the project tasks too, and a Projects write of `ts-0297-jv` notes its task so the
  next poll does not tell it as a change.
- Pacing: the pass reads the client's `RateLimit` as the repo pass does. GraphQL may count its limit in points
  rather than requests (inferred, to check in the owner's live run); the pass treats the numbers it is given as the
  repo pass does and does not guess a cost. Zero remaining is `rate_limit` with the reset time.
- An item that leaves a project (its issue still exists) is told as a change to the Stage 5 task of that issue on
  the next repo read (status back to `open` or `closed`); the builder checks it with a test and says what it saw.
- A project that cannot be read marks the source stale with the failure's cause (as the repo pass does) and the
  pass stops until the next interval.
- The periodic full reconcile of the repo pass is unchanged; a project pass is always a full read, so it needs none.

## Success criteria

- Fake project: an item's Status changed on the fake shows as one `task.changed` within one interval, with the new
  status and version. An item added shows as changed; an item deleted shows as `task.removed`.
- A write by the pack itself (`note`) is not told as a change by the next poll.
- A `list` between two passes drops the pass that began before it.
- `projectsPollSeconds` of 1 polls each second on fake timers; an invalid value (0, text) falls back to the default.
- Zero remaining makes the source stale `rate_limit` and no request is sent until the reset time.
- The Stage 5 watch tests stay green.

## Tests

Write these first, on the fake timers of `packs/github/test/watch.test.ts`.
- The cases above through `createWatcher` with a project reader, and through the stdio provider once.
- Red on today's code: a changed Status is never told.

## Notes

- From `ts-0295-yc`: the watcher is seeded with the repos' tasks alone, so today the repo poll can tell a project
  issue's change with the plain issue's status and version, undoing the project's option. This item fixes it: a task
  a project holds keeps its option and joined version (`joinVersion`) in what the repo poll tells.
- Area: `packs/github/src/watch.ts`, `changes.ts`, `provider.ts` (settings), the pack manifest where `pollSeconds` is
  declared, `packs/github/test/watch.test.ts`, the fake.
- Poll cost and the chosen default are in the owner's check (`ts-0302-kg`); this item sets no number except the
  placeholder 30.
- The test rule of Stage 5 applies: no test touches the real home, a real daemon, the keychain or the network.
- Owner decisions: the split's Decision 2 (separate setting, placeholder default).

### Built

Tests first; red at runtime before the code. In `packs/github/test/watch.test.ts` 18 of the 45 tests failed on the
pre-change `watch.ts` and `provider.ts` (the other 27, the Stage 5 tests and the no-projects case, passed there and
stay unchanged), and the new stdio test timed out waiting for a `task.changed` on the pre-change code. All pass now.

- `src/watch.ts`: the watcher keeps `plain` (the plain task per issue from the repos), `items` (the last project
  read) and `known` (what core was told). `known` is always `deps.overlay(plain, items)`; `apply` computes the new
  overlay and tells each key whose version differs (`task.changed`), and each key that is gone (`task.removed`, cause
  from the repo read, else `deleted`). That one path fixes the ts-0295 gap: the repo poll and the reconcile tell a held
  task with its option and `joinVersion`. `WatchDeps` gains `projects`, `readProject` and `overlay`; `configure` takes
  `projectsPoll`; `seed(plain, items)`. Two timers (`repo`, `projects`), passes serialized through one chain, one
  `generation`, one `paused`, one `stopped`. `nextAfter` / `untilReset` pace both loops from the client's `RateLimit`
  (low water doubles the interval; zero left is stale `rate_limit` and no request until the reset).
- `src/provider.ts`: `DEFAULT_PROJECTS_POLL_SECONDS = 30`; `initialize` passes `projectsPollSeconds` through
  `wholeAtLeast(..., 1, 30)` (invalid falls back to 30); `list` always seeds `rest` and `items`; the watcher deps
  `projects`, `readProject`, `overlay` (`projectTasks`); `failed` takes the project and accepts `ProjectCapped`.
- `pack.yaml`: setting `projectsPollSeconds` (integer, minimum 1, default 30).
- `host/tests/config_get.rs`, `host/tests/config_command.rs`: the new key in the expected setting lists.
- Tests in `watch.test.ts`: "a Status change in a project is one task.changed with the new status and version in one
  interval", "an item added to a project is a task.changed from nothing", "an item deleted from a project is a
  task.removed with the cause deleted", "a pass that finds nothing new tells nothing, however often it reads", "a list
  while a project pass is reading drops that pass, and the next pass tells what is then new", "projectsPollSeconds of
  1 reads the projects each second", "projectsPollSeconds of %j falls back to 30" (0, -1, 1.5, 'ten', null), "at zero
  left the project pass is stale with cause rate_limit and sends nothing until the reset", "a project that cannot be
  read makes the source stale with the failure cause, and the pass stops", "the repo poll tells a task a project holds
  with the project's option and joined version", "the reconcile keeps a held task's option too", "an issue that leaves
  its project is told as a change back to the plain open task", "a project pass does not move the repo pass: with no
  projects named there is only the repo timer" (green before too), "stop ends both timers", "note makes the next
  project pass tell nothing for the version a write made, and a later one still". In `provider-stdio.test.ts`: "watch
  with projectsPollSeconds 1 tells a Status change of a project item, repo poll an hour away".
- What I saw for an item that leaves a project: the next PROJECT pass tells one `task.changed` from the held task
  (`In Progress`, option) to the plain open task (status `open`, `fields.project` and `fields.project_status` set to
  null), with the repo's issue version. A repo read in between does not tell it, since the last project read still
  holds the item.

### Decisions for the owner

- A project read failure that is not a rate limit pauses BOTH loops until the next `list`, as a repo failure does.
  Alternative: pause only the project loop and let the repo loop run. Recommend keeping it: one stale source, one
  recovery path, and the owner sees a single cause.
- Leave-project is told at the next project pass, not the next repo read (the brief said the latter). Alternative:
  re-read the project on every repo pass. Recommend keeping it: it costs no extra requests and the delay is one
  project interval (30 s).
- Project removals use cause `deleted`, also for an issue of a repo that is not read. Alternative: tell nothing for
  those. Recommend keeping it.
- Passes are serialized (one chain), so a slow project read delays the repo pass. Alternative: let them overlap and
  guard each separately. Recommend serialized: the client's shared rate limit makes overlap no faster.
- A project item's issue content is not read for the plain base: `plain` is the repo poll's. Alternative: read the
  issue through the project. Recommend keeping it (one source of truth for plain tasks).
- The project loop is not armed when the board names no project, and the repo loop is not armed when it names no
  repo. Alternative: always arm both. Recommend keeping it: no idle timers.
- For `ts-0297-jv`: `note(task)` sets `known` to what it is given and adds to `plain` only a non-draft task that
  `plain` lacks. Pass it the held task (the joined version) after a write; the plain base stays the poll's.

- Reviewer (2026-12-08): took the Decisions as recommended. Decision 1 matches Stage 5, whose repo pass also pauses
  the watch on a failure other than the rate limit until the daemon's next `list`. Decision 7 is carried into
  `ts-0297-jv`'s Notes. Re-ran the github pack's tests (310 pass) and the two Rust config test files (80 pass); with
  the overlay taken out of a pass's diff, ten were red; restored.

### Not done, by design

- Apply on held issues and the calls of `note` after a Projects write: `ts-0297-jv`.
- The live run, the real GraphQL point cost and the chosen default for `projectsPollSeconds`: `ts-0302-kg`.
