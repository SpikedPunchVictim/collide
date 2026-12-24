---
id: ts-0552-uf
kind: task
status: ready
run: "run-1798072605345-0"
suggest: "fold:ts-0356-kf"
title: "Check task.<field> templates against the provider's declared fields"
owners: []
links:
  - { type: raised-by, to: ts-0350-aq }
---

## Goal

core/src/pack_check.rs (TASK_TEXT, task_text_tag) refuses task text at pack load with a list of task members that hold text, because a pack load does not know the fields a provider declares in initialize (plan 0.5). A {{ task.<name> }} that no provider declares and that is not on the list passes the load. The env builder has to refuse it.

## Success criteria

A role or phase env template that uses task.<name> where the provider declares no template field of that name is refused, with a test.

## Tests

## Notes
