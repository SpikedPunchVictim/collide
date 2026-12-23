---
id: ts-0493-wz
kind: task
status: done
title: "Open the window larger"
owners: []
links: []
---

## Goal

The window opened at Tauri's default of 800 by 600, too small for the pages (owner, 2026-12-23).

## Success criteria

- The window opens at 1280 by 900, about the size the owner set by hand.

## Tests

- The app's build reads the configuration. The size is looked at in the next build of the app.

## Notes

- `app/src-tauri/tauri.conf.json`. The size a person leaves the window at is not remembered: that needs Tauri's
  window-state plugin, a new dependency.
