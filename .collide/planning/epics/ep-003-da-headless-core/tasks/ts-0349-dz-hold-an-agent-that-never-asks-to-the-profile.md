---
id: ts-0349-dz
kind: task
status: ready
title: "Hold an agent that never asks to the profile, and tell each run its rules"
owners: []
links:
  - { type: blocked-by, to: ts-0344-cc }
  - { type: blocked-by, to: ts-0345-kv }
---

## Goal

Refuse to start an agent with no sandbox and no permission prompts unless it runs inside Stage 3f's profile and proxy,
and put the run's rules in its prompt.

## Success criteria

- A fake adapter that declares it never asks is refused at preview and at start without containment, with the reason;
  with it, the run starts.
- The prompt's rules block lists the write roots, the hosts and what a refusal looks like, as Stage 3e's does.
- A take-over runs outside the profile, and its start says so.
- Claude runs keep Stage 3e's sandbox: the two never nest.

## Tests

- Preview and start tests with the fake adapter; a snapshot of the rules block.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 3f: Whole-process containment.
- `ts-0338-uc` holds the question of moving Claude here. Linux containment stays Deferred.
