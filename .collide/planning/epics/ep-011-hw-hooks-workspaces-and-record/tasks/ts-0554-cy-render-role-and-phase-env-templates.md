---
id: ts-0554-cy
kind: task
status: ready
run: "run-1798086793449-0"
suggest: "keep"
title: "Render role and phase env templates where hooks and agents start"
owners: []
links:
  - { type: raised-by, to: ts-0356-kf }
---

## Goal

core/src/env_template.rs `layered_env` builds the env from validated templates, but nothing calls it. host/src/file_run.rs:1686 passes role.env raw into the agent child, so a role such as fixtures/packs/orchard/pack.yaml:65 gets the literal text {{ task.labelId }}; the hook executor (host/src/hooks.rs, HookCommand.env) gets no templates either. A fan-out instance also needs `instance` filled. Check for an existing wiring item under ep-011-hw first.

## Success criteria

A run whose role and phase env hold templates starts its agent and hooks with rendered values, a phase value winning; a refused template stops the launch with the variable named.

## Tests

## Notes
