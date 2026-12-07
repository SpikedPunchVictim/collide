---
id: ts-0285-jp
kind: task
status: done
title: "Briefs: decisions, suggestions and waiting"
owners: []
links:
  - { type: blocked-by, to: ts-0284-xk }
---

## Goal

Stage 6d, "Briefs" (0.10, Task flow; owner, 2026-11-29): the built-in prompts tell a build's agent three things.

1. File a decision as a question with options and a recommendation, not as prose ("Builds file their 'Decisions for the
   owner' as such questions"): `collide task create "<question>" kind=question options='["A","B"]' recommended=A`.
2. Suggest an answer for each follow-up with `suggest` (`keep`, `fold:<id>`, `carry` or `dismiss`), and never answer.
3. When the build ends in `review` and a person must act, say so before it ends with `wait`: `waiting=person` and
   `clears` (the one action that ends the wait, at most 200 characters). The `on_end` move to `review` keeps them.

Today the only built-in brief is the builder's definition, `BUILDER_DEFINITION` in `host/src/builtin_roles.rs` (the
`collide` pack ships a manifest and no prompt files yet, `packs/collide/pack.yaml`), and `collide guide`
(`host/src/guide.rs`, `TASK_FORMS`) lists the forms an agent may use. The reviewer's and the acceptance check's prompts
come with Stage 3's and Stage 8's pack files; this item does not write them.

## Success criteria

- `BUILDER_DEFINITION` says, in the same plain style and wrapped at 120 columns:
  - a decision that needs the owner is a question item with `options` (2 or more short labels) and the `recommended`
    one, one item for each, filed with `collide task create`, and not left in the last reply;
  - each follow-up carries `suggest=<answer>`, which is only a suggestion: the person answers;
  - an agent never calls `fold`, `move`, `resolve` or any person-only op (it is refused; the guide's text says so);
  - when the work is done and a person must do something before it can finish, `collide task <id> wait waiting=person
    clears="<the one action>"` before the final report, and nothing otherwise. A wait on another run is `agent` and a
    wait on something outside the project is `external`.
- `collide guide` lists the new forms (`create` with `options`/`recommended`/`suggest`, `wait`), each as an example that
  `parse_task` reads, and the list of ops a run's agent is refused includes `fold` (`ts-0272-ru`).
- The task's own id is known to the agent. How the brief names it must be read from the run's first message (see Notes);
  the builder does not guess.
- No other text changes. The existing assertions of `builtin_roles.rs` keep passing (the follow-up sentence, the scratch
  task sentence, the final report sentence, the 120-column test, the front matter).

## Tests

Write first, in the module tests of `host/src/builtin_roles.rs` and `host/src/guide.rs` (their existing style: the text
`contains` the command, whitespace flattened):

- the definition names `options`, `recommended`, `suggest`, `wait` and `waiting=person`;
- every command line the definition quotes parses with `parse_task` (a test that extracts the backticked `collide task`
  lines), so the brief cannot name a form the CLI lacks;
- the guide's forms parse and the person-only line includes `fold`;
- line length and front matter tests still pass.
- A fake-Claude run (`host/tests/adapters/claude/`) whose script follows the brief ends in `review` with `waiting` and
  `clears` written on its task and a question with `options` filed private and `raised-by` the task. No real `claude`.

## Notes

- Plan: Stage 6d bullet "Briefs"; 0.10, Task flow and Follow-ups. Area: `host/src/builtin_roles.rs`,
  `host/src/guide.rs`, `host/src/adapters/claude/launch.rs` (`ALLOWED_TOOLS` is `Bash(collide:*)`; the new commands need
  no change).
- The stage says "the built-in prompts" in the plural. Only one exists today (split, gaps). If the first message of a
  run (the item's text) is built elsewhere (`host/src/file_run/`), the builder checks whether the task id is in it.
- Real-`claude` checks are the coordinator's (Stage 3e's rule: opt-in, ledger). Do not run one.
- Do not make the brief longer than a screen. Prefer one sentence for each rule.

### Built

- `host/src/builtin_roles.rs`, `BUILDER_DEFINITION`: two new paragraphs after the follow-up paragraph, one sentence for
  each rule. A decision that needs the owner is a question item, one for each, with `options` (2 or more short labels)
  and `recommended`, filed with `collide task create`. Each follow-up gets `suggest=<answer>` (`keep`, `fold:<id>`,
  `carry`, `dismiss`), only a suggestion. The agent never calls `fold`, `move`, `resolve` or a person-only op. When
  the work is done and a person must act, `collide task <id> wait waiting=person clears="<the one action>"` before
  the final report, `waiting=agent` and `waiting=external` for the other two, and no `wait` otherwise. The earlier
  text is unchanged.
- The task's id: a file run's first message is the whole task file (`read_task` in `host/src/file_run.rs`, passed as
  `Begin.task_text` by `FileRuns::start`), so its front matter has the `id:` line. The brief says the `<id>` is on
  the `id:` line at the top of the first message, and that a message with no such line is not a plan item. A prompt
  run (`start_quick` in `host/src/file_run/quick_run.rs`) sends `task.body` or `task.title` of a scratch task: no
  front matter, no id, and the plan's `wait` does not apply to a scratch task.
- `host/src/guide.rs`: `TASK_FORMS` is 6 forms. The `create` form shows `[suggest=<keep|fold:<id>|carry|dismiss>]`
  and its example carries `suggest=keep`; a new form `collide task create <title> kind=question options=<json list of
  labels> recommended=<label>` (example `options=["A","B"]`); `wait` was there (`ts-0275-yq`). The closing paragraph
  says `collide task <id> move` (Keep) is refused to a run's agent, beside `fold`. `PERSON_ONLY_OPS` is unchanged:
  `fold` and `move` are refused to an agent but are no person-only op (a person at a terminal is not asked to
  confirm), as `judge_write` in `host/src/daemon.rs` has it.
- No pack, core, app or wire change; `pnpm gen` not needed.

Tests, all seen red at runtime against the old text (the file compiled, the assertions failed) before the text
and forms were written:

- `host/src/builtin_roles.rs`: `the_definition_names_the_forms_of_a_decision_a_suggestion_and_a_wait`,
  `every_collide_task_line_the_definition_quotes_is_read_by_the_cli_parser` (extracts the backticked `collide task`
  lines, splits them as a shell does and runs `parse_task`),
  `the_definition_quotes_a_question_create_with_options_and_a_wait_for_a_person` (the parsed create is a question with
  `options` and `recommended`; the parsed `wait` has `waiting=person` and `clears=`),
  `the_definition_says_a_suggestion_is_only_one_and_the_agent_never_answers`,
  `the_definition_names_where_the_agent_reads_its_tasks_id`. The 120-column, front matter, follow-up, scratch and
  final-report tests pass unchanged.
- `host/src/guide.rs`:
  `the_guide_lists_a_create_of_a_question_with_options_and_a_recommendation_that_the_parser_reads`,
  `the_guide_lists_suggest_on_a_create_that_the_parser_reads`,
  `the_guide_says_move_is_refused_to_a_runs_agent_and_is_no_person_only_op`. The test of a form read as another form
  now loops over the `create`, `link` and `wait` forms, so a sixth form does not shift an index.
- Checks: `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all
  --check` clean; `cargo nextest run --workspace` 6313 passed, 1 skipped; `pnpm typecheck` and `pnpm check` clean. No
  TypeScript file changed, so the Playwright suite and `pnpm test` were not rerun.

### Decisions for the owner

- The fake-Claude run the item asks for is not built. The harness (`host/tests/adapters/claude/fixtures/fake_claude.py`)
  has no step that runs the `collide` CLI, and a file run does not move a plan item to `review` (`on_end` for plan
  items is Stage 8; the same finding as `ts-0275-yq`). A test's worth is not enough: it needs a new step type, a
  plan board with the built `collide/plan` pack in the run's rig, and Stage 8's `on_end`. What exists instead:
  `host/tests/daemon_follow_ups.rs` covers the daemon half with the run's agent as caller (a question with `options`
  is private and `raised-by` its task; `wait` is kept by the move to `review`; `suggest` is written as sent; `fold`,
  `move` and `resolve` are refused), and the new tests above cover that the brief quotes only forms the CLI reads.
  Alternative: add a fake-Claude step that runs a shell command, with Stage 8. Recommend: do that in Stage 8, and the
  coordinator's real-`claude` check then follows the brief.
- A prompt run has no task id in its first message (see Built). The brief tells the agent to skip `wait` there, which
  is right today because a scratch task has no `wait`. Alternative: the daemon puts a line "Your task is <key>." in
  the first message of a run, or the CLI accepts a `this` id for the run's own task. Recommend: neither now; revisit
  when a plan item runs through `collide/quick` (Stage 8).
- `move` and `fold` are named in the brief and the guide as refused, not as person-only: `PERSON_ONLY_OPS` stays five
  ops, because a person at a terminal does `fold` and `move` without a confirmation. The criterion's "the person-only
  line includes `fold`" is met by the existing sentence in the guide's run paragraph (`ts-0272-ru`) that names `fold`
  as refused, not by adding `fold` to the person-only list. Recommend: as built.
- Plan text: none.

### Not done, by design

- The fake-Claude run that follows the brief: Stage 8 (first decision).
- The reviewer's and the acceptance check's prompts: Stage 3 and Stage 8 pack files, as the item says.
- A real-`claude` check that an agent follows the brief: the coordinator's (Stage 3e's rule).
