---
id: ts-0294-uv
kind: task
status: ready
title: "GitHub pack: declare the Status options as statuses"
owners: []
links:
  - { type: blocked-by, to: ts-0293-cb }
---

## Goal

The pack declares the Status options of the named projects as statuses, in the categories `board.yaml` maps them to.
An option the mapping does not list is declared under its own name, in category `backlog`, marked `unmapped`. No task
is read yet.

What exists. `INITIALIZE_RESULT` in `packs/github/src/provider.ts` is a constant: the three statuses of
`issues.ts` `STATUSES` (`open` ready, `closed` done, `not_planned` dropped), `categoryStatus { ready: open, done:
closed, dropped: not_planned }`, the kinds `issue` and `pull-request` with those statuses and `TRANSITIONS`, and the
ops. Core takes a task's category from the source's declared statuses (`core/src/corpus.rs` `insert`, `category_of`);
a task whose status is not declared becomes an invalid entry, "status `X` is not declared by source `S`"
(plan 0.10, "A status no one mapped", last sentence). `ts-0291-ej` adds `StatusDecl.unmapped`; `ts-0293-cb` keeps the
project's Status field and its options.

What this adds (plan: Stage 6c, last criterion; 0.10, "A status no one mapped" and the status-mapping line "GitHub").
- The `initialize` result is built per board, after the check. Statuses = the Stage 5 three, then each Status option
  of each named project, once by name (two projects with the option `Done` give one status).
- An option listed in `status_mapping.github.categories` under a category is declared in that category. An option
  listed nowhere is declared in `backlog` with `unmapped: true`. Names are compared exactly (inferred; the plan says
  nothing about case: Decision 7). Order is the project's option order.
- The result also declares the kind `draft` (statuses: the options and `No status`; a transition between any two)
  and two fields of the tasks `ts-0295-yc` builds, `project` and `project_status` (strings, filterable).
- A project item may have no Status value. The pack declares one more status for it, `No status`, in category
  `backlog` and not `unmapped` (Decision 8; the name is inferred to be GitHub's own word for an empty column, to check
  in the owner's live run). A mapping that lists a status of that name moves it to that category.
- `categoryStatus` keeps its Stage 5 three. The pack resolves a category for a Projects item itself, in `apply`
  (`ts-0297-jv`); core's `categoryStatus` is the one-per-source label and cannot say "`closed` for an issue and `Done`
  for a project item" (see the split's gaps).
- The kinds' `statuses` and `transitions` include the option names, so a Projects item's status is valid for its
  kind. The builder checks how core validates a task's status against its kind (`core/src/corpus.rs`, `item.rs`) and
  does the least that makes a project-backed task valid; any change to core goes back to the split, not into this
  item.
- A Status option named exactly `open`, `closed` or `not_planned` collides with a Stage 5 status: the source is stale
  with cause `other` and words that name the option (inferred to be rare; Decision 7).
- When the source is stale and the options are unknown, the result declares the Stage 5 three and every status the
  mapping lists, so a cached task keeps its category. An unlisted option's cached task may then read invalid until the
  source recovers: the builder checks what core does and records it in the item (a Decision for the owner if it
  hides a task).

## Success criteria

- A project with options `Todo`, `In Progress`, `Done` and a mapping `ready: [Todo]`, `active: [In Progress]`,
  `done: [Done]` declares those three in those categories, each not `unmapped`, and `No status` in `backlog`.
- With the mapping omitted, all three are declared in `backlog` with `unmapped: true`.
- A mapping that lists `Done` and `Shipped` where the project has only `Done`: `Shipped` is not declared, and the
  stale-source status list still holds it.
- Two projects with overlapping options declare each name once. The option order of the first project is kept.
- An option named `closed` makes the source stale `other` with the name in the reason.

## Tests

Write these first.
- `packs/github/test/provider-stdio.test.ts`: the `initialize` result over the fake with each case above; a
  Stage 5 board (no projects) gives today's constant exactly (the existing test stays green).
- A Rust test is not needed here; `ts-0298-qa` checks the corpus's category for such a status end to end.

## Notes

- Area: `packs/github/src/provider.ts` (`INITIALIZE_RESULT` becomes a function of the board and what `check` found),
  a new `packs/github/src/statuses.ts`, `packs/github/test/`.
- Nothing here writes a status or reads a task.
- The test rule of Stage 5 applies: no test touches the real home, a real daemon, the keychain or the network; none
  runs the real `gh` or reads a real token.
- Owner decisions: the split's Decision 7 (exact names; collision words); build as recommended unless told otherwise.
