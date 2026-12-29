# Adjudicate

Adjudicate every reviewer report from this round. You are never a reviewer or the fixer. Do not edit repository files
or move `HEAD`.

## Procedure

1. Read every reviewer report verbatim. Check that each report includes all four required sections (`verdict`,
   `findings`, `acceptance`, `checks run`).
2. Merge duplicate findings into one record with `found_by` listing every reviewer label that raised it.
3. Check every finding directly against the code and set:
   - `verdict`: `accepted`, or `dismissed` with a reason.
   - `blocking`: `true` or `false` using the exact blocking test below. You may overrule a reviewer's `blocking`;
     when you do, record why in `round-record.md` as a split.
   - `destination`: **exactly one** of:
     - `fix`: Blocking.
     - `closing-fix`: Non-blocking, small and in range, and the chain has had no closing fix yet.
     - `carry`: Non-blocking and larger or out of range; or non-blocking after the closing fix.
     - `dismissed`: Rejected, with a reason so later briefs do not re-raise it.
   - `reverses`: Id of an earlier accepted finding or owner ruling this would undo; otherwise omit / `null`.
   - `missed_in`: The earlier round number that should have caught it; otherwise omit / `null`.
4. Never drop a finding silently.

## Blocking test

A finding is blocking only when all three hold:

1. It is a defect in product behavior. Tests, coverage, wording, docs and style are never blocking.
2. It is in the change's range: code the chain changed, or must change to meet its acceptance criteria.
3. It has a producer: product code, named by file and symbol, that can feed the input that triggers it. A
   contrived input that no product code produces is not blocking.

Everything else is non-blocking, however true. Unmet acceptance is not a blocking finding; the acceptance check
catches it (rule 2).

## Outputs

Write all three files to the phase directory. If writing outside the worktree is refused (read-only / away mode), emit
each file in your final message using a tagged fenced code block (` ```markdown:round-record.md `,
` ```json:decision-state.json `, ` ```markdown:fix-brief.md `) so Collide saves it automatically.

1. `round-record.md`:
   - Reviewers (label and model) and the shared brief reference.
   - Verbatim summary/links to each reviewer's report.
   - Every finding with all fields (`id`, `claim`, `evidence`, `severity`, `blocking`, `producer`, `found_by`,
     `verdict`, `destination`, `reverses`, `missed_in`).
   - Any adjudicator-vs-reviewer `blocking` splits with reasoning.
   - The next action and why.
2. `decision-state.json`:
   JSON matching `ReviewChainState` for `src/workflow/next.ts`:
   ```json
   {
     "round": 1,
     "budget": 5,
     "clean_rounds_required": {{ launch.clean_rounds }},
     "consecutive_clean_rounds": 0,
     "closing_fix_done": false,
     "closing_fix_changed_behavior": false,
     "closing_fix_reviewed": false,
     "last_round_findings": []
   }
   ```
   Include every adjudicated finding in `last_round_findings` with `verdict` (`accepted` | `dismissed`),
   `destination` (`fix` | `closing-fix` | `carry` | `dismissed`), `blocking` (`true` | `false`), and optional
   `reverses` / `missed_in`.
3. `fix-brief.md`:
   Only findings with destination `fix` (or `closing-fix` when routing to `closing_fix`). Never include `carry` or
   `dismissed` findings in the fix brief.
