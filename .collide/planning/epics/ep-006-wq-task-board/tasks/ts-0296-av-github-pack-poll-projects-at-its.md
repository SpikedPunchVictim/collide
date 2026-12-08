---
id: ts-0296-av
kind: task
status: ready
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
