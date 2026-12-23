---
id: ts-0473-yj
kind: task
status: ready
title: "Fill Up next by itself, within caps (Autopilot)"
owners: []
links:
  - { type: blocked-by, to: ts-0470-sg }
  - { type: blocked-by, to: ts-0471-hx }
---

## Goal

Build Autopilot's rules in the daemon (revision 25; notes 42 and 43).

## Success criteria

- On six linked tasks with runs at once 2, the most `unblocks` go first, at most two run, and none starts before what
  it waits on has landed. With Every task off, nothing starts until a person adds it.
- At $1 a day with runs of $0.40 the third does not start, and Up next says why. The day is local midnight to
  midnight.
- Turning it on is refused to a run's agent and waits as a confirmation for the Desk.
- Its runs have no person present: permission requests are refused and recorded. The setting for its other questions
  works both ways.
- Private items are left out, and an untrusted author's task waits.

## Tests

- The fill order, both caps, midnight, and each refusal, with a fake clock.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 11: Group runs, integration, write-back.
