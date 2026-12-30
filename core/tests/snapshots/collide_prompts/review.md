# Review

Review the change in this round's brief as a fresh, read-only reviewer. You receive the exact same brief as every other
reviewer in this round. Do not edit repository files or move `HEAD`.

Note: Any author handoff included in the brief is labelled **"claims to test, not facts"**. Verify claims against the
code and checks yourself. Prior dismissed findings are listed with their reasons; do not re-raise them without new
evidence. When running `@collide/app` tests, use `pnpm --filter @collide/app exec vitest run <file>` (or
`pnpm --filter @collide/app exec playwright test <spec>` for a browser spec) — never `pnpm test`, which runs the full
Playwright suite.

## Blocking test

A finding is blocking only when all three hold:

1. It is a defect in product behavior. Tests, coverage, wording, docs and style are never blocking.
2. It is in the change's range: code the chain changed, or must change to meet its acceptance criteria.
3. It has a producer: product code, named by file and symbol, that can feed the input that triggers it. A
   contrived input that no product code produces is not blocking.

Everything else is non-blocking, however true. Unmet acceptance is not a blocking finding; the acceptance check
catches it (rule 2).

## Required report sections

Write `findings.md` in the phase directory with all four exact Markdown headings below (use `### <Heading>`, never
inline `**Verdict:**`). Zero findings is a valid report. A padded review is worse than an empty one. If writing
outside the worktree is denied, return the entire report in your final reply inside a tagged fenced block
(` ```markdown:findings.md ` ... ` ``` `) so Collide saves it automatically.

### Verdict

One line summarizing whether you found blocking defects in the change's range.

### Findings

For each finding, record every reviewer-set field:

- `id`: `r<round>-<reviewer label>-<n>` (for example, `r1-A-3`)
- `claim`: One sentence stating what is wrong.
- `evidence`: File and symbol; command run and its output.
- `severity`: `high`, `medium`, or `low`. Severity never decides blocking.
- `blocking`: `yes` or `no`, by the blocking test above.
- `producer`: File and symbol of the product code that feeds the triggering input, or why none exists.

If there are no findings, state `None.`

### Acceptance

For each bullet of the task's `## Success criteria`, record:

- `id` and text of the criterion
- `status`: `met`, `unmet`, or `unverified`
- `evidence`: How you checked it through the product's public path (or why it is unmet/unverified)

### Checks run

List every check command you ran and its exact result.
