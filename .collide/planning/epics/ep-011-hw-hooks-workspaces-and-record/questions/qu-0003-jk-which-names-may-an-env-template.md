---
id: qu-0003-jk
kind: question
status: resolved
resolved_by: ts-0356-kf
run: "run-1798086793449-0"
options: ["as-0.5","three-only"]
recommended: "as-0.5"
title: "Which names may an env template use?"
owners: []
links:
  - { type: raised-by, to: ts-0356-kf }
---

## Question

ts-0356-kf says templates take only template fields, phase.dir and model.name. Plan 0.5 also allows run.slug, phase.label, round, model and instance, and the orchard pack uses phase.label and run.slug. I followed 0.5: core/src/env_template.rs accepts those too, each held to the safe token (round is a number). "as-0.5" keeps that. "three-only" removes the extra names, and the orchard pack env then stops rendering.

## Decision

as-0.5 (2026-12-23), chosen for the owner while the queue was being worked. The orchard pack needs the extra names,
and each is held to the safe token. The owner may reverse it.
