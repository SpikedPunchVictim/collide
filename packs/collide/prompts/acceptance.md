# Acceptance

Check every bullet of the task's `## Success criteria` as a fresh, read-only agent who has not taken part in the build,
review, or fix chain. Do not edit repository files or move `HEAD`.

## Rules

1. Verify each criterion through the product's public path, not through a test seam or a synthetic input alone. When
   running `@collide/app` tests, use `pnpm --filter @collide/app exec vitest run <file>` (or
   `pnpm --filter @collide/app exec playwright test <spec>`) — never `pnpm test`, which runs the full Playwright suite.
2. An item that requires the owner's confirmation is `met` only when that confirmation is recorded.
3. A task with no success criteria has nothing to check; write `"items": []`. Acceptance never passes by default.

## Outputs

Write both files to the phase directory. If writing outside the worktree is refused (read-only / away mode), emit each
file in your final message using a tagged fenced code block (` ```markdown:acceptance.md `, ` ```json:acceptance.json `)
so Collide saves it automatically.

1. `acceptance.md`: one section per criterion with its status (`met`, `unmet`, or `unverified`) and concrete evidence.
2. `acceptance.json`:
   ```json
   {
     "items": [
       { "id": "c1", "text": "...", "status": "met", "evidence": "..." }
     ]
   }
   ```
