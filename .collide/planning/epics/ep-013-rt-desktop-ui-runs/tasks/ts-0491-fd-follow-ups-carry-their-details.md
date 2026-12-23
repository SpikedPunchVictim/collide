---
id: ts-0491-fd
kind: task
status: ready
title: "Make a run's follow-ups carry their details"
owners: []
links: []
---

## Goal

A follow-up a run files says enough for a person to decide on it, and for a later agent to start it, without the run's
report (owner, 2026-12-23). In the first run of `ts-0320-zv`, `ts-0488-un` came with a title and four empty sections:
what the agent knew was only in its last reply.

## Success criteria

- `collide task create` takes the text of the item's sections, and `collide guide` and the builder's words show how.
- A task that a run's agent files with an empty Goal is refused, and the message says what to add. A question needs its
  Question text in the same way. A person may still create an item with a title alone.
- The builder is told to give what it saw, where (file and line), why it matters, and how to tell it is done.
- The review shows the start of each follow-up's Goal under its title.

## Tests

- Host: an agent's create with no goal is refused and writes nothing; with one, the file holds the text; a person's
  create with a title alone still works.
- Plan pack: text with a heading or front matter in it cannot add a section or a field.
- View test: a follow-up's Goal in the review, and one filed before this with none.

## Notes

- IMPLEMENTATION_PLAN.md: 0.10, Follow-ups, and Stage 9a. The builder's words are in `host/src/builtin_roles.rs`.
