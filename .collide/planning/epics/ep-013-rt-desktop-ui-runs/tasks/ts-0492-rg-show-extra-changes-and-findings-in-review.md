---
id: ts-0492-rg
kind: task
status: ready
title: "Show a run's extra changes and findings in its review"
owners: []
links:
  - { type: blocked-by, to: ts-0491-fd }
---

## Goal

Give a run's agent a way to tell the person what it improved along the way and what it noticed (owner, 2026-12-23).
Today both are only prose in its report, and follow-ups are first presented at the review.

## Success criteria

- An agent records an extra change (what, why, which files) and a finding (what, where, how sure it is) as it works,
  through the `collide` command. Each is an event of its run, and the builder is told when to use which: work left to
  do is a follow-up, a decision for the owner is a question, and anything else worth knowing is a finding.
- The review has the sections "Also changed" and "Findings". Neither is there when it would be empty.
- One press turns a finding into a follow-up with its text and a `raised-by` link. A second press makes no second one.
- The Overview shows follow-ups, questions, extra changes and findings while the run works, as they are recorded.
- The text is shown as text only, is limited in length, and only the agent of the run can record for it.

## Tests

- Host: each kind is recorded for its own run and refused for another; the limits; still there after a restart.
- View tests: the two sections, none, and the press that makes a follow-up.
- A browser case with a fake agent: a finding shows on the Overview before the run ends, and becomes a task at the
  review.

## Notes

- IMPLEMENTATION_PLAN.md: 0.10, Follow-ups; 0.11; Stages 9a and 9b. Extends `ts-0390-zc`, which answers follow-ups.
