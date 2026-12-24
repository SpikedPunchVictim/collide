---
id: ts-0553-dj
kind: task
status: done
run: "run-1798072605345-0"
suggest: "keep"
title: "Format collide-bridge main.rs"
owners: []
links:
  - { type: raised-by, to: ts-0350-aq }
---

## Goal

cargo fmt --all changes app/src-tauri/src/bin/collide-bridge/main.rs around line 384 (.with_terminals(...)) on the branch as it stood before ts-0350-aq, so anyone who formats the workspace picks up an unrelated diff.

## Success criteria

cargo fmt --all --check passes on main.

## Tests

## Notes

### Built (2026-12-23)

- Already formatted on the Overview's branch when run nine was accepted; nothing more to change.
