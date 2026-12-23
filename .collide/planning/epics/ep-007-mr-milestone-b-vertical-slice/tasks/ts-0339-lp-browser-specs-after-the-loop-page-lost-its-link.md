---
id: ts-0339-lp
kind: task
status: done
title: "App: browser specs still go through the Loop page, which nothing links to"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

`ts-0319-wy` replaced the Tracks preview and the Queue's later page with live ones. "Open the Loop page" was only on
those two, so no control opens the Loop page now, and the specs that press it time out after 90 s each. `pnpm test`,
and so CI, cannot pass.

## Success criteria

- The owner chooses: the Loop page goes and its specs drive Launch, Tracks and Queue; or a link to it comes back until
  `ts-0320-zv` is done.
- Nothing only the Loop page offers is lost unseen: the budget field, presence, host allows, follow-ups and the review
  diff each have a place on the new pages, or are named here as dropped.
- `pnpm test` passes in full.

## Tests

- The 14 specs under `app/browser/` that name "Open the Loop page", and `fake-tasks.spec.ts` ("every button on the
  Tasks page names a verb and a noun"), which fails for a cause not looked into.

## Notes

- Seen on 2026-12-22 in a browser run stopped part way: 8 specs had failed, 6 of them through the missing button by
  reading (`fake-budget`, `bridge-hosts`) and `fake-first-run`'s likely so. The later files were not reached.

### Built (2026-12-22)

- The specs drive Tracks and Queue through `app/browser/support/pages.ts`. Nothing the Loop page offers is missing
  there: the prompt with its budget, guard and presence, the run and its allowed hosts are on Tracks, and the review,
  follow-ups, host and check cards are on Queue. The folder field is in the board menu and on the first-run page.
- **Two Queue states had been lost** and are back: while it is read, or cannot be read, it no longer says "Queue is
  clear", and packs that wait for trust say so with a way to review them.
- The `fake-tasks` failure was the drawer's "Launch…", which broke the verb-and-noun rule; it is "Launch the task…".

- **The Loop page is deleted** (the owner's choice, 2026-12-22): `LoopPage.tsx`, `Repository.tsx`, `TracksPreview.tsx`
  and the frame's fallbacks. The unit tests of the parts that live on render Tracks and Queue
  (`app/test/support/run-pages.tsx`).
- **A fault that move found:** the Queue opened the first item of any run, while the changes shown are the followed
  run's. An older review could offer Accept with none of its changes shown. Only the followed run's item opens now; the
  others have "Open the run".
