---
id: ts-0360-dv
kind: task
status: ready
title: "Run the `dev worktree` fixture pack through the daemon"
owners: []
links:
  - { type: blocked-by, to: ts-0353-vr }
  - { type: blocked-by, to: ts-0354-dn }
  - { type: blocked-by, to: ts-0355-vk }
  - { type: blocked-by, to: ts-0358-tu }
---

## Goal

Pass Stage 7's acceptance with the Orchard fixture pack: provision, fail, resume, remove and record.

## Success criteria

- `create`, a `failed` map step, `resume`, then `ready`.
- `cleanup` takes a timed-out run's lane down, with its host server processes and containers (`ps`, `docker ps`).
- `remove` is refused until the task is done at base.

## Tests

- One end-to-end daemon test on the fixture pack; the container part is opt-in.

## Notes

- IMPLEMENTATION_PLAN.md, Stage 7: Hooks, workspaces and record.
- Never touch the Orchard repo itself. Its names stay in the pack and fixture folders.
