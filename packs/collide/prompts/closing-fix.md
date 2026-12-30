# Closing Fix

Apply only the accepted findings assigned in `adjudicate/fix-brief.md` with destination `closing-fix`. This phase runs
at most once per chain.

## Rules

1. Keep edits strictly limited to the small, non-blocking, in-range `closing-fix` findings.
2. Do not add new scope or touch unrelated files.
3. Run the relevant checks and tests after editing. When running `@collide/app` tests, use
   `pnpm --filter @collide/app exec vitest run <file>` (or `pnpm --filter @collide/app exec playwright test <spec>`) —
   never `pnpm test`, which runs the full Playwright suite.
4. Write `closing-fix.json` to the phase directory (or emit it in a ` ```json:closing-fix.json ` fenced block in your
   final message if writing outside the worktree is refused):
   ```json
   {
     "changedBehavior": false,
     "items": [
       { "id": "r1-A-1", "status": "fixed", "evidence": "..." }
     ]
   }
   ```
   Set `changedBehavior` to `true` if any edit changed product behavior (so one more review round runs), or `false`
   if edits changed only comments, formatting, docs, or tests.
