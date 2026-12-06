---
id: ts-0269-ak
kind: task
status: ready
title: "The restyle's parts: state colours, shadows, callouts and focus"
owners: []
links:
  - { type: blocked-by, to: ts-0268-wz }
---

## Goal

The app takes the parts of mock round 13 that use the colour system `ts-0268-wz` builds: shadows, the state colour map,
Queue items, hub chips, callouts, the top bar, focus and motion (`docs/mockups/board.html`, notes 83 to 87; owner
approved as drawn, 2026-12-04; plan revision 38).

## Success criteria

- **Shadows only on what floats** (note 83). Popovers, menus, dialogs and a card under the pointer have a shadow; a
  card at rest has a border only.
- **State colours from one map** (note 84). Running is info, waiting on you is warning, red is for faults only, blocked
  is neutral, done is success. The board's categories follow it: Ready is neutral (a queued item is normal), Active and
  Review carry the colour. Every state is still written in words beside its colour (0.11).
- **Queue items are plain cards** (note 85). No item is tinted; the "Wants to reach a host" chip carries the warning
  colour.
- **Hub chips are grey** (note 86). "Unblocks N" is a fact, not a state.
- **Callouts, the top bar, focus and motion** (note 87). A callout has a border and a pale fill in its tone, and its
  text stays the body colour. The top bar takes 6% of the primary (12% in dark). Buttons show a 2 px focus ring,
  fields a 3 px glow. Hover and focus change in 150 ms; `prefers-reduced-motion` turns transitions and animations off.
- No new colour hex: every colour is a role from `ts-0268-wz`'s scheme blocks, and its scans and contrast test stay
  green.

## Tests

Write these first:

- unit: the category-to-tone map (Ready neutral; Active and Review coloured; each state's word present);
- unit (the views that render them): a Queue item has no tint class and the host chip has the warning tone; a hub
  chip has the neutral tone; a callout of each tone keeps the body text colour;
- browser: a card at rest has no shadow and one under the pointer has; a focused button shows its ring; with reduced
  motion emulated, a card's transition duration is near zero.

## Notes

- Mock: notes 83 to 87 in `NOTES`; the rules for `.card`, `.chip`, `.callout`, `.topbar` and `:focus-visible`, and
  the state and category tokens, in `docs/mockups/board.html`.
- Not in this item (note 88): the writing rules, a new name for "the run's panel", date and count formats, list states
  and title bands. They wait for a later mock round.
