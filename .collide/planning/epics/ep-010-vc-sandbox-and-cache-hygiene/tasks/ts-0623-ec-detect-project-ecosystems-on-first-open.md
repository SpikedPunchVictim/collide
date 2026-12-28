---
id: ts-0623-ec
kind: task
status: ready
title: "Detect project ecosystems on first open and offer opt-in cache optimizations"
owners: []
links: []
---

## Goal

When a project folder is opened for the first time, detect its programming environments and offer configurable, host-owned pipeline cache optimizations (or let the user skip them), without pre-installing external tools.

## Success criteria

Read-only marker detection runs on first open (Rust, TS/JS, Go, C/C++, C#/F#, Java/Kotlin) and checks PATH for optional accelerators (sccache, ccache). UI presents Enable selected, Skip, and Never ask for this project. Never silently downloads executables; missing accelerators require explicit confirmation. Cache dirs are per-board and trust-scoped (untrusted repos default to isolated or skip). Settings exposes toggle, disk size, and Clear cache (ts-0560-cc).

## Tests

## Notes
