---
id: ts-0557-pn
kind: task
status: done
title: "One side panel, over every page"
owners: []
links:
  - { type: blocked-by, to: ts-0540-ov }
---

## Goal

The side panel is the same on every page (owner, 2026-12-23). On Tasks and Planning it sat beside the page and pushed
it narrower; on the Overview it lay over it.

## Success criteria

- A task and an epic open in a panel over the right side of the page, at any window width. The page does not move.
- It keeps one width across the pages, and its edge is dragged on each of them.
- A click outside closes it. A click that opens another task shows that task in it instead.
- A click in the Desk, or in a window or menu above the panel, leaves it open, and so does a text selection that ends
  outside.
- It slides in once when it opens, and not with reduced motion.

## Tests

- Browser cases in `app/browser/fake-drawer.spec.ts`.

## Notes

- `DrawerShell` in `app/src/drawer/Drawer.tsx` is the one box. No page places it.
- Drawn in `docs/mockups/board.html`.

### Built (2026-12-23)

- `DrawerShell` is fixed over every page and closes on an outside click. The Dock, dialogs and menus keep it open.
- Every check passed on the merged code, the real-daemon browser specs included.
