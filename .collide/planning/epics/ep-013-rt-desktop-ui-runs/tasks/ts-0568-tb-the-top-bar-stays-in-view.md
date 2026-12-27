---
id: ts-0568-tb
kind: task
status: ready
title: "The top bar stays in view"
owners: []
links: []
---

## Goal

The top bar scrolls away with the page, and takes the waiting count and the page buttons with it.

## Success criteria

- The bar stays at the top while any page scrolls, in light and in dark, at 1280 by 900 and at a small window.
- What sticks under it (an open Overview row's line, a page's own headings) stops below it, not behind it.
- An item reached by keyboard is never hidden behind the bar.
- Side panels, menus and Full view are still drawn in the right order.

## Tests

- Browser: scroll the Overview and Tasks; the waiting count and the page buttons are in view, and an open row's line is
  just under the bar; tab through a long review.

## Notes

- From the UX review of the real app, 2026-12-26 (owner asked for the findings as tasks, 2026-12-27).
- `app/src/frame/Frame.tsx`. The bar wraps to two lines in a narrow window, so its height is not fixed.
