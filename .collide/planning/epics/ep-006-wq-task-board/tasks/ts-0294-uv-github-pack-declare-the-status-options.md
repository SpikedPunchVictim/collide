---
id: ts-0294-uv
kind: task
status: done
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

### Built

- `packs/github/src/statuses.ts` (new): `projectStatuses(mapping, found)` gives the statuses after the Stage 5 three:
  each option of each project once, in the first project's order, in the category the mapping lists it under, else
  `backlog` with `unmapped: true`; then `No status` in `backlog` (not unmapped), or in the category a mapping lists it
  under. With `found` null (the source is stale, the options are unknown) it declares every name the mapping lists, in
  the mapping's order, then `No status`. Names are compared exactly. `collidingOptions(project)` lists the options
  named `open`, `closed` or `not_planned`. `anyToAny(names)` gives a transition between any two.
- `packs/github/src/provider.ts`: `INITIALIZE_RESULT` stays, as the result for a board with no project (so a Stage 5
  board gets today's constant, exactly). New `projectsResult(board, found)` builds the result for a board that names
  projects: statuses are the Stage 5 three then the project statuses; `issue` and `pull-request` hold all of them with
  a transition between any two; the new kind `draft` holds the options and `No status` alone; two fields are added,
  `project` and `project_status` (strings, filterable). `categoryStatus`, the ops and the id patterns are unchanged.
  `initialize` returns it with `found` when the check passed and with null when the source is stale.
  `projectCheck` turns a found project with a colliding option into a stale `other`, with words that name the project
  and the option(s) ("`acme/projects/3` has a Status option named "closed", which Collide uses for a GitHub issue
  state (open, closed, not_planned): rename the option in the project").
- No Rust changed; no wire type changed (`pnpm gen` not needed).

What core does (checked, no core change made):
- `core/src/corpus.rs` `category_of` finds a task's category in its kind's statuses, and if the kind has no such status,
  in the source's. Nothing else validates a status against its kind, and no code in `core/src` or `host/src` reads
  `transitions`. So a project-backed task is valid as soon as its status is among the source's declared statuses; the
  kinds' lists are kept complete anyway, as the item says.
- A status the source did not declare makes the task an invalid entry ("status `X` is not declared by source `S`").
  `declare_source` says what is held keeps its category, but on a host start the cached tasks are loaded again under the
  declaration that `initialize` just gave (`host/src/corpus_service.rs` `cached_corpus`).

Tests, new, in `packs/github/test/provider-stdio.test.ts` (19): the three-option project with a full mapping; the
mapping omitted; a mapping with no categories; an unlisted option; exact names (`todo` is not `Todo`); the project's
option order; `Done` and `Shipped` over a project with only `Done`; the stale list with the mapping; the stale list with
no mapping; two projects with overlapping options; an option named `closed`, and one named `open` or `not_planned`; a
mapping that lists `No status`; the kinds and their transitions; the two fields; `categoryStatus` and the ops; a Stage 5
board with a mapping and no projects (same as with neither); a board with repos and projects; a second `initialize`
after the project changed its options.

Red at runtime: with the new declaration stubbed back to the old constant and the collision check taken out, 17 of the
19 failed on their expected values (a missing status, kind, field or stale notice). The two that passed are guards that
the old code already met: the Stage 5 board with a mapping and no projects, and `categoryStatus` with the ops. The
existing `initialize declares the contract` test stays green unchanged.

### Decisions for the owner

1. **A declaration made while the source is stale stays until the provider restarts.** The pack declares once, in
   `initialize`; the host does not ask again when the source recovers, and a project that gains an option later is not
   re-declared either. So after a stale start, a task in an option the mapping does not list reads as an invalid entry
   ("status `X` is not declared by source `S`") until the next restart, even once GitHub is readable. That hides the
   task: it is a Decision. (The host re-declares a source only for a new provider
   instance: `corpus_service.rs`.) Options:
   (a) the host re-runs `initialize` for a source when it recovers from stale and when a project's options change (a
   provider notice, say `source.redeclare`); (b) core declares every unknown status of a task from a source with
   `unmapped` projects as `backlog`/`unmapped` instead of invalid; (c) accept it, as a restart fixes it. Recommend (a),
   as its own item before `ts-0298-qa`, which would catch it end to end. Nothing here changes core.
2. **`issue` and `pull-request` hold all statuses, with a transition between any two**, not only the options. An
   issue in a project takes the option as its status (the owner's 2026-12-08 decision). Alternative: keep the Stage 5
   three and add the options as separate lists. Recommend as built: one rule, and GitHub lets any option be set.
3. **`No status` is also in the `issue` and `pull-request` kinds**, since an issue in a project may have no Status
   value. It is also declared when the source is stale, so a cached draft keeps its category.
4. **A name the mapping lists under two categories** takes the first as the board wrote it. The mapping's own schema
   does not forbid it. Alternative: refuse it in `check_board`. Recommend as built, and say so in the plan.
5. **A mapping that lists `open`, `closed` or `not_planned`** is ignored for those names (the Stage 5 three keep their
   categories), and a stale source does not declare them twice.
6. **The `setStatus` op's `status` enum is not widened.** It lists the three names and the categories; a write by an
   option's own name needs the names in it. `ts-0297-jv` must widen it (the enum is built from the declared options, or
   dropped for a string) or the op's own schema refuses the option name before the pack sees it.
7. **The collision words** name the project and every colliding option and say to rename it. The item says only "words
   that name the option".

Plan text proposed (0.10, "A status no one mapped"): "A source that names projects declares the three statuses of a
GitHub issue, then each Status option of each project once, by name, in the first project's order, and `No status`
for an item with no value. A name the status mapping lists under two categories is declared in the first. A project
whose option is named `open`, `closed` or `not_planned` makes the source stale (`other`). A source that cannot read
GitHub declares the three, `No status` and every status the mapping lists. A declaration is made at `initialize` and
held until the provider restarts."

- Reviewer (2026-12-08): Decision 1 confirmed in `corpus_service.rs` (a source is declared only from `initialize`)
  and taken as (a): filed as its own item, before `ts-0298-qa`. Decisions 2, 3, 5, 6 and 7 taken as recommended;
  Decision 6 is carried into `ts-0297-jv`. Decision 4 needs no rule here: `check_board` already refuses a status
  listed under two categories (`StatusInTwoCategories`), so the first-wins code is a guard only; drop that sentence
  from the proposed plan text. Re-ran the github pack's tests (261 pass); with the `unmapped` flag dropped, five were
  red; restored.

### Not done, by design

- A re-declaration on recovery or when options change: Decision 1; it needs a core or host item, not this one.
- Reading project items and the tasks' `project` and `project_status` values: `ts-0295-yc`. The poll: `ts-0296-av`.
- Writing a status, and widening the `setStatus` enum: `ts-0297-jv`.
- The corpus's category for such a status end to end, with the Rust fake: `ts-0298-qa`. Core's reading of `unmapped`:
  `ts-0299-uk`. The live check that `No status` is GitHub's word for an empty column: `ts-0302-kg`.
- No Rust changed, so `cargo nextest` was not run.
