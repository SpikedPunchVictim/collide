---
id: ts-0415-he
kind: task
status: active
title: "Put Collide in the menu bar, with notifications"
owners: []
links: []
---

## Goal

Keep Collide useful with its window closed (0.11). There is no tray code, and `host/src/notifications.rs` has no
caller (read in the code, 2026-12-23).

## Success criteria

- The icon shows the Queue's count and the nearest cache countdown, and its menu opens an item, stops a run and quits.
- Closing the window destroys the webview and keeps the app running. The app and its WebKit processes stay under 80
  MiB, measured as S2's addendum does.
- A new Queue item raises a notification that holds no task text while that setting is off. Notifications are off
  until the person turns them on.

## Tests

- The menu and text builders with a seeded title; the memory figure is recorded here.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 9b: Tracks, output, take-over and the menu bar.
