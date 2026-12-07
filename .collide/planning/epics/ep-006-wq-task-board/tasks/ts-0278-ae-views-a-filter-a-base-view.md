---
id: ts-0278-ae
kind: task
status: done
title: "Views: a filter, a base view and a description"
owners: []
links:
  - { type: blocked-by, to: ts-0277-fc }
---

## Goal

Stage 6d, 0.10 (Views) and open question 10 (decided 2026-11-29, "built with Stage 6d"): a view file takes three more
keys, so that the filter bar can save on any view.

- `filter`: a CEL expression of the same names as `where`, applied to the members after `include` and `closure` are
  joined and `exclude` is taken out, and over the built-in views.
- `over`: the name of a built-in view (`ready`, `bottlenecks`) whose members the view starts from. Open in the stage
  (split D9, and a contradiction with note 98, see Notes). This item takes it.
- `description`: one line in words, shown beside the view in the view menu (note 97: "each with a line in words"). Open
  in the stage (split D10); this item takes it.

`ts-0190-tz` (done) built the wire-level `filter` of `task.list` (`narrowed` in `host/src/daemon.rs`) and the filter
bar's Save as a view, and left the view-level key "not planned yet" (its "Not done, by design"). `View` in
`core/src/view.rs` has none of the three keys, and `check_view` and `evaluate_view` (`core/src/view_eval.rs`) know
nothing of them.

## Success criteria

- `View` gets `filter: Option<String>`, `over: Option<String>` and `description: Option<String>` (serde names as
  written, `deny_unknown_fields` stays). `check_view` refuses: an empty `filter` or one over `MAX_CEL_SOURCE_BYTES` (the
  same errors as `where`); an `over` that is not a built-in name; an `over` beside `where`, `include` or `closure` (a
  view starts from a built-in or from its own rules, not both); a `description` over 200 characters or with a line
  break. New `ViewError` variants each name the key.
- Membership is `(where ∪ include ∪ closure ∪ over's members) - exclude`, then cut to the members `filter` keeps. The
  filter compiles and is budgeted as a `where` is (`compile_view_with`, `check_cost`, `evaluate_pass`), and a bad one is
  that view's failure only (`ViewFailure::Expr`). The view's report cuts `members` and `steps` to what is left, as
  `narrowed` does for the wire filter, and the closure's cycle list is cut the same way.
- `over: ready` keeps the order and the `unknown_blockers` and `cycle` of the built-in. A `filter` over `bottlenecks`
  keeps its order.
- The wire `filter` of `task.list` still applies after the view, so a saved view and a typed filter compose.
- `schemas/` and `packages/pack-sdk/src/generated/` are regenerated with `pnpm gen`; the app's generated types follow.
  `task.views` returns each view's `filter`, `over` and `description`.
- A view file and a pack's `views:` entry take the keys alike (`host/src/views.rs`). `collide tasks --view` over a view
  with a `filter` lists the kept members. The CLI's view display (`host/src/task_cli.rs`) names the filter.
- 0.10's view text and the table of view keys in the plan name the three keys. (A plan revision is the coordinator's;
  this item lists the sentences that must change in its Notes when done.)

## Tests

Write first:

- `core/tests/view_expr.rs` or a new `core/tests/view_filter.rs`: `filter` after `where`, after `include`, after a
  `closure` (the steps are cut and layers that empty are dropped); a task excluded stays out; a `filter` that errors on
  a task counts that task as an error and drops it; a `filter` too costly is refused for that view only.
- `over: ready` and `over: bottlenecks` with and without a `filter`: members, order, `cycle`; an `over` with a `where`
  is refused; an `over: nothing` is refused.
- `description` limits.
- Host: a view file with the three keys over a fixture board through `task.list` (`host/tests/`, as the existing view
  tests); the wire `filter` composed with a view `filter`.
- A change to the base does not change a saved copy: a view with `where` copied from another keeps its members when the
  other changes (a view is a value; the test documents it).
- `pnpm gen` leaves a clean diff after its output is committed.

## Notes

- Plan: 0.10, Views (name rules, membership, closure, built-in and pack views); open question 10; Stage 6d bullet "A
  view-level `filter`". Area: `core/src/view.rs`, `view_eval.rs`, `view_builtin.rs`, `core/src/owner/task.rs`
  (`ViewReport`), `host/src/views.rs`, `host/src/daemon.rs` (the `View { .. }` literal in `narrowed` needs the new
  fields), `host/src/task_cli.rs`.
- Contradiction to settle before filing (split D9): note 98 and the stage say a saved view "copies that view's rules in"
  and rejects a `from:` reference. A built-in has no rules to copy: `ready` depends on the blockers' states, so no CEL
  of one task says it (the comment in `packs/plan/pack.yaml`). A copy of its current members is a frozen list.
  Recommended: `over`, which names a built-in only. Core holds the built-ins, so a pack update cannot change it. The
  alternative is to leave Save off on a built-in view, and change criterion 9 of the stage.
- Where the filter applies in code: preferably in `evaluate_view`, so every caller of a view gets it (`task.list`, the
  CLI, the closure walk, the Queue lanes). Do not put it in `narrowed`.
- The sentences of 0.10 to change when this is done: the view key list, the `filter` rule, the built-in views sentence,
  and open question 10 (built).

### Built

- `core/src/view.rs`: `View` has `filter`, `over` and `description` (`Option<String>`, `deny_unknown_fields` kept).
  `check_view` refuses an empty or over-long `filter`, an `over` that is no built-in name, an `over` beside `where`,
  `include` or `closure` (one error per key), and a `description` over 200 characters or with a line break (`\n`,
  `\r`, U+0085, U+000B, U+000C, U+2028, U+2029). New `ViewError` variants: `EmptyFilter`, `FilterTooLong`, `BadOver`,
  `OverBeside`, `DescriptionTooLong`, `DescriptionLineBreak`; each message names its key.
- `core/src/view_eval.rs`: `compile_view_with` compiles the `filter` as a `where` is (`compile_with_hook`,
  `check_cost`). `evaluate_view` joins `(where + include + closure or over's members) - exclude`, then cuts it by the
  `filter` over the members' rows (one `evaluate_pass`, same budgets). The cut applies to `members`, `steps` (an
  emptied step is dropped), a closure's `cycle` and `part_problems`. Filter errors and budget counts add to the
  `where`'s counts. A bad filter is that view's `ViewFailure::Expr`. `over` keeps the built-in's order,
  `unknown_blockers` and `cycle`. The wire `filter` of `task.list` still runs after the view, in `narrowed`.
- `host/src/task_cli.rs` and its stored help fixture: the `--view` text says a view's `filter` has already cut the
  members. `task_daemon.rs`: a doc line only. Host and pack views needed no code: both load `View`.
- `packs/plan/pack.yaml`: a one-line `description` on the four flow views.
- `pnpm gen` ran twice with an identical diff the second time (schemas, pack-sdk types). The app needed no change.
- Tests: `core/tests/view_filter.rs` (33 tests); host test
  `a_view_file_with_filter_over_and_description_lists_the_kept_members_and_the_wire_filter_composes_with_it` in
  `host/tests/daemon_corpus.rs`. The fixture `fixtures/views/invalid/unknown-key.yaml` and its test used `filter` as the
  unknown key; they now use `colour`.
- Seen red at runtime (against a stub with the new fields and no logic): 24 of the 33 core tests. The 9 that passed on
  the stub are the ones that hold on a no-op (serde round trip, `exclude` wins, no `filter` as before, and the like).
  The host test was written after the core logic and was not seen red.
- Checks: build, nextest (6304 run; 3 failed on the first run, the unknown-key fixture, its test, and the stored help
  text, all fixed and rerun green), clippy, fmt, `pnpm test` (Playwright 336 passed, plan pack 1243), typecheck, app
  build, `build:packs`, `pnpm check`: all green. No flake showed.

### Decisions for the owner

- One `ViewFailure::Expr` covers both `where` and `filter`; its text says "`where:` or `filter:` is refused" and the
  error itself names what is wrong. Recommended: keep it. A keyed variant would change the criterion.
- `over` keeps the built-in's `cycle` and `unknown_blockers` whole even when the `filter` cuts the members, because
  they name tasks that are not members of `ready`. A closure's `cycle` is cut with its steps. Recommended: keep.
- An empty `description` is allowed (the item says only a limit). Recommended: keep.
- The CLI has no view list; "names the filter" is the `--view` help sentence. The report has no `filter` field. If the
  owner wants the filter text printed with a listing, `ViewReport` needs a field. Recommended: not now.
- The filter's `evaluate_pass` runs over the members' rows only, so `not_reached` and `over_task_budget` count member
  rows, not the corpus.

### Not done, by design

- IMPLEMENTATION_PLAN.md is not edited. Sentences of 0.10 to change: the view key list (add `filter`, `over`,
  `description`); the `filter` rule (applied after the join and `exclude`, over built-in views too, cuts members and
  steps); the built-in views sentence (a view may start `over` one); open question 10 (built); the ts-0190 notes
  (a saved view over a built-in is `over`, not a copy of rules).
- No Save over a view and no UI for the keys (later items). No on_end or Queue lane use of `filter`.
