---
id: ts-0555-ae
kind: task
status: ready
run: "run-1798086793449-0"
suggest: "keep"
title: "Refuse COLLIDE_ names in a role or phase env"
owners: []
links:
  - { type: raised-by, to: ts-0356-kf }
---

## Goal

0.5 applies templates after COLLIDE_*, so core/src/env_template.rs `layered_env` lets a pack env overwrite a COLLIDE_ variable. host/src/file_run.rs:2960 `layered_env` and the hook executor set their markers later, but any COLLIDE_ variable passed in as `collide` (for example COLLIDE_SPAN) can be replaced, which can break tracing or stopping a run. core/src/pack_check.rs does not check env keys.

## Success criteria

A manifest whose role or phase env key starts with COLLIDE_ is refused at load, with a test.

## Tests

## Notes
