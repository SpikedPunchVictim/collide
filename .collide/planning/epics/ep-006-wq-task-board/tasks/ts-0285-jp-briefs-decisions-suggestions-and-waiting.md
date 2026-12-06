---
id: ts-0285-jp
kind: task
status: ready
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
