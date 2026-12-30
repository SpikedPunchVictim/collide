# Fix

Apply only the accepted findings assigned in `adjudicate/fix-brief.md` with destination `fix`.

## Rules

1. Change only what the assigned `fix` findings need. Do not touch unrelated code or fold in `carry` items.
2. A fix that needs new scope (a rewrite or a new feature) is **not** a fix. Report it `not fixed` with the reason so
   the adjudicator can carry it as its own task.
3. Run the relevant checks and tests after editing. When running `@collide/app` tests, use
   `pnpm --filter @collide/app exec vitest run <file>` (or `pnpm --filter @collide/app exec playwright test <spec>`) —
   never `pnpm test`, which runs the full Playwright suite.
4. For every assigned finding, report either:
   - `fixed`: files changed and check/test evidence; or
   - `not fixed`: reason it could not be fixed within this scope.
