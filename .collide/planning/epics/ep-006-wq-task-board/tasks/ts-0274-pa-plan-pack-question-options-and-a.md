---
id: ts-0274-pa
kind: task
status: done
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

### Built

- `packs/plan/src/item.ts`: the named limits `OPTIONS_MIN` (2) and `OPTION_MAX` (80), and `optionsProblem(options,
  recommended)`, which `checkQuestion` calls first. It refuses `recommended` with no `options`, a non-list, fewer than
  two labels, a label that is not 1 to 80 characters, has an edge space or a control character, two labels equal
  ignoring case, and a `recommended` that is not exactly one of the labels. The message names both fields, for example
  `"recommended" must be one of "options" (A, B), not "C"`. A bad one reads as `task.invalid`. A label with a control
  character is checked with `CONTROL` from `op-util.ts`; `op-util.ts` has only type imports, so there is no cycle.
- `packs/plan/src/create.ts`: `checkCreate` refuses `options` or `recommended` on any kind but a question ("is for a
  question: leave it out"), and checks them with `optionsProblem` for a question. `fileOf` writes `options` (a JSON
  list, which is valid YAML) and `recommended` after `run:` and before `title:`.
- `packs/plan/src/person-ops.ts`: `resolveProblem` takes `choice` or `text`. Both together are refused naming both.
  `choice` is checked by `noteProblem` (1 to 200 characters). `RESOLVE.prepare` writes `choice` or the trimmed `text`
  to `## Decision` with `withDecision`. `resolved_by` is `human:<date>` as before. The wall is unchanged: a run's agent
  is refused by `agentRefusal`, and the daemon's `person_only_request` still holds the op for a person.
- `packs/plan/src/provider.ts`: the `create` schema has `options` (array of strings, `minItems` 2, labels 1 to 80) and
  `recommended`. The `resolve` schema has `choice` (1 to 200) and `oneOf: [{required: [text]}, {required: [choice]}]`
  in place of `required: [text]`. `text` stays the first alternative, so a bare CLI value still sets `text`. The CLI
  reads `options` as JSON because the schema says `array` (`host/src/task_args.rs` is unchanged).
- `host/src/task_cli.rs`: one paragraph in the help for `kind=question options='["A","B"]' recommended=A` and
  `resolve choice=<...>` or `text=<...>`.
- `task.get` returns `options` and `recommended` in `fields` with no code: they are frontmatter fields.
- `pnpm gen` changes nothing: the arguments are opaque JSON Schema.
- Tests. `packs/plan/test/item.test.ts` (new `describe` for options and recommended): options kept as fields, without
  `recommended`, `recommended` not in the options (names both), differing only in case, with no options, duplicates
  ignoring case, a table of nine bad lists or labels, an 80-character label valid, a task with options read as it is.
  `packs/plan/test/questions.test.ts` (new `describe` "a question with options"): list with fields; two `task.invalid`
  cases; `create` writes the exact file text; a table of 12 refusals (task, proposal, spike; one option; not a list;
  numbers; empty label; 81 characters; case duplicates; `recommended` not an option, with no options, not text), each
  writing nothing; `resolve` with a choice equal to an option, with own words, 200 accepted and 201 refused, empty or
  line-break or non-text refused, `choice` with `text` refused naming both (and not as "unknown argument"), `text`
  still works, no options takes free words, `by` with `choice`, neither refused; a run's agent refused on `resolve`
  and allowed to `create` a question with options. The declared-schema expectations in `provider.test.ts`,
  `transitions.test.ts` and the initialize test in `questions.test.ts` follow the new `resolve` declaration.
  `host/tests/task_cli.rs`: `create_of_a_question_takes_options_as_a_json_list_and_recommended_as_text`,
  `create_refuses_options_the_provider_does_not_accept_and_writes_nothing` and
  `resolve_with_a_choice_is_a_person_only_op_that_waits_as_a_confirmation`.
- Red at runtime: the tests were written first and run with only the two constants added. 40 failed: 13 in
  `item.test.ts` and 27 in `questions.test.ts` (the invalid-list, `create` and `resolve` groups), on the missing
  behavior (for example `options` accepted on a task, `choice` refused as an unknown argument). The ones that passed
  already are "lists with options", "`text` still works" and the agent's refused `resolve`. For the three Rust tests I
  put the four pack source files back to the committed text for one run (read from git, no write to it), and all three
  failed; then I restored my files.
- Checks: `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all --check` clean; `cargo nextest run --workspace` 6234 passed, 1 skipped; `pnpm test` exit 0
  (`packs/plan` 1151 passed; the Playwright suite 336 passed, 4 skipped, with the bridge and fake-owner specs in it, no
  timeout); `pnpm typecheck`, `pnpm --filter @collide/app build`, `pnpm build:packs --out <temp>/packs` and
  `pnpm check` clean; `pnpm gen` no change.

### Decisions for the owner

- The limits: 2 or more labels and no upper count; each label 1 to 80 characters, trimmed, with no control character.
  Alternative: cap the count (say 8) so a card stays readable. Recommend: as built; the drawer is ts-0282-ba's, and a
  cap is one constant if it hurts.
- `recommended` is an exact, case-sensitive match of one label. Alternative: match ignoring case. Recommend: as built,
  so the drawer and the Queue can compare with `===`.
- A `choice` that equals an option ignoring case is written as the option's label (coordinator, 2026-12-07): no two
  options are equal ignoring case, so the match is one option, and `choice=a` from a terminal is not "own words".
  Any other choice is written as typed. The drawer and the Queue still compare exactly.
- `text` stays the first alternative of `resolve`'s `oneOf`, so `collide task resolve <id> "words"` keeps setting
  `text`. Alternative: make `choice` the bare one. Recommend: as built, for compatibility.
- `options` and `recommended` sit after `run:`, before `title:`, in a new file. Hand-written files may put them
  anywhere.
- Any kind but a question that is given `options` or `recommended` is refused, a spike and a proposal too.
- A question with no `options` takes a `choice` as free words, with the same 1 to 200 rule. `text` remains for a
  longer decision.
- Plan text: none needed.

### Not done, by design

- Keep on `resolve` (a run's decision, in the same call): `ts-0276-pd`. The `questions.keep` setting was not read.
- The drawer's decisions list, telling "chose an option" from "own words": `ts-0282-ba`.
- The agent briefs that tell a build's agent to file `kind=question options='[...]' recommended=...`: `ts-0285-jp`.
- Take recommendation, and the recommended option first with "(Recommended)" in the Queue: Stage 9a.
