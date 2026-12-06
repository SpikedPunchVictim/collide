---
id: ts-0274-pa
kind: task
status: ready
title: "Plan pack: question options and a choice"
owners: []
links:
  - { type: blocked-by, to: ts-0273-ng }
---

## Goal

Stage 6d, 0.10 (Task flow, "A decision on a task is its own question item"; the `collide/plan` question bullet): a
question may carry `options` (short labels) and `recommended` (one of them), and `resolve` takes a `choice`: one of the
options, or the person's own words. `resolve` still writes `## Decision` and `resolved_by` as before, and only a person
resolves (the two walls, `agentRefusal` in `transitions.ts` and the daemon's `person_only_request`, are unchanged).

Today `checkQuestion` and `checkField` in `packs/plan/src/item.ts` know `needs`, `resolved_by` and nothing about
options; `QUESTION_OPS` in `provider.ts` declares `resolve` with `by` and `text`; `RESOLVE` and `withDecision` in
`person-ops.ts` write the section.

## Success criteria

- A question's frontmatter may hold `options`: a list of 2 or more labels, each 1-80 characters, no two equal ignoring
  case; and `recommended`, one of them exactly. A `recommended` that is not one of the `options`, or `recommended` with
  no `options`, is a problem on the item (`task.invalid`) when read, and is refused when written. Open in the stage: the
  label and count limits; this item takes these and puts them in named constants.
- `create` of a question takes `options` and `recommended` (JSON arrays and strings from the CLI as other typed args
  are). A decision with `options` is a question; another kind that is given them is refused.
- `resolve` takes `choice`. When the question has `options`, `choice` is one of them, or any text of 1-200 characters
  that is not (the person's own words). The `## Decision` section holds the choice; `resolved_by` stays `human:<date>`.
  The existing `text` argument still works; `choice` and `text` together are refused naming both. A question with no
  `options` may take a `choice` as free words.
- The drawer and the Queue need to tell "chose an option" from "own words": they compare the section's text with
  `options`. No new field holds the answer (open in the stage; split D8 covers what the list shows).
- Keep is the next item's (`ts-0276-pd`). A run's agent cannot resolve (unchanged); it can file a question with options.
- `task.get` of the question returns `options` and `recommended` in `fields`.

## Tests

Write first, in `packs/plan/test/questions.test.ts` (and `item.test.ts`):

- Read a question with options and a recommended one; one with a `recommended` not in `options` is invalid with a
  message that names both; duplicate options are invalid.
- `create` with `options` and `recommended` writes them; a task given `options` is refused.
- `resolve` with `choice` equal to an option; with other words; with 201 characters (refused); with `choice` and `text`
  (refused); with no `options` on the question.
- A run's agent that calls `resolve` is refused, as before.
- `host/tests/task_cli.rs`: `collide task create "<title>" kind=question options='["A","B"]' recommended=A` reaches the
  provider as typed args, and `resolve choice=A` does.

## Notes

- Plan: 0.10, Task flow ("A decision on a task is its own question item"), and the question bullet under the plan pack's
  kinds. Stage 6d criteria 3 (the first half) and 4.
- Area: `packs/plan/src/item.ts` (`checkQuestion`, `checkField`), `create.ts` (`checkCreate`), `person-ops.ts`
  (`RESOLVE`, `NOTE_MAX`, `noteProblem`, `withDecision`, `humanBy`), `provider.ts` (`QUESTION_OPS`),
  `host/src/task_args.rs` (nothing expected; the schema decides how an array is given).
- Take recommendation and showing the recommended option first, tagged "(Recommended)", in the Queue are Stage 9a's. The
  drawer's decisions list is `ts-0282-ba`.
- `questions.keep` has no code today (it is a setting of Stage 9a): this item must not read it.
