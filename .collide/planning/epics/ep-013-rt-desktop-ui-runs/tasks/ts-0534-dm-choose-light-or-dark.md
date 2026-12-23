---
id: ts-0534-dm
kind: task
status: done
title: "Choose light or dark"
owners: []
links: []
---

## Goal

The dark colours were built (`ts-0268-wz`) and nothing turned them on. Settings, General has an Appearance choice (owner,
2026-12-23).

## Success criteria

- Match my system (the default), Always light and Always dark. A pick takes effect at once and is kept between starts.
- With Match my system, the window changes when the system does.
- A dark window does not flash white as it opens.

## Tests

- Each kept value against a light and a dark system, in the app and in the script that runs before it; one browser spec.

### Built

- `app/src/lib/appearance.ts` and `app/src/settings/AppearanceChoice.tsx`. The choice is kept with the window's other
  state, so it is this machine's and no repo file holds it.
- `app/public/appearance.js` draws the scheme before the first paint.
- Looked at in dark with made-up data: the Tasks page, the graph, Tracks, the output, a review with a diff, the drawer
  and Settings.

### Remaining

- The title bar follows the system, not the pick: setting it needs a window permission the app does not have.
