---
id: ts-0323-pj
kind: task
status: ready
title: "Workflows: deterministic review briefs, fast-fail checks and scope-based routing"
owners: []
links:
  - { type: blocked-by, to: ts-0318-dx }
---
## Goal

Cut multi-phase review wall clock in three ways: generate review briefs deterministically in code instead of burning
an LLM turn per round, run fast deterministic checks before launching LLM reviewers so compile/lint/unit errors fail
in seconds, and expose diff scope metrics to workflow `when:` expressions so tiny or test/docs-only diffs can take a
fast path.

## Success criteria

- Built-in `collide/review` generates each round's review brief deterministically from the task text, `git diff`
  summary/range, check outputs, and prior dismissed findings (no dedicated LLM `brief` phase).
- A fast-fail `script` gate phase runs affected checks (typecheck, lint, `collide-checks`, affected unit tests)
  before fan-out LLM review starts, looping straight back to fix on deterministic failure without paying reviewer
  turns.
- The workflow engine exposes diff scope variables (e.g., `diff.linesChanged`, `diff.files`, `diff.paths`) to CEL
  `when:` clauses so packs can route trivial/docs/test-only changes to a lighter review path (e.g., single reviewer
  or straight to acceptance).

## Tests

- Engine tests verifying CEL `when:` routing on diff stats (small diff takes fast path; core code diff takes full
  fan-out review).
- Deterministic brief builder unit tests verifying dismissed findings and diff ranges are included cleanly.
- Review-loop test confirming a failing fast-fail gate skips reviewer fan-out and routes directly to fix.

## Notes

- Preserves every rule of `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` (fresh read-only reviewers, identical brief,
  blocking test, acceptance check).
