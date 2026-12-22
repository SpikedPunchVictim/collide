---
id: ts-0339-lp
kind: task
status: ready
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

- The 14 specs under `app/browser/` that name "Open the Loop page", and `fake-field.spec.ts` ("every button on the
  Field names a verb and a noun"), which fails for a cause not looked into.

## Notes

- Seen on 2026-12-22 in a browser run stopped part way: 8 specs had failed, 6 of them through the missing button by
  reading (`fake-budget`, `bridge-hosts`) and `fake-first-run`'s likely so. The later files were not reached.
