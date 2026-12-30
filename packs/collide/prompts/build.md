# Build

Implement the assigned task in this worktree.

## Instructions

1. Read the task goal, `## Success criteria`, and all relevant files before making changes.
2. Keep the change minimal and scoped strictly to the task. Do not refactor unrelated code.
3. Run the relevant typechecks, lints, and tests for what you changed and verify they pass. When running `@collide/app`
   tests, use `pnpm --filter @collide/app exec vitest run <file>` (or
   `pnpm --filter @collide/app exec playwright test <spec>`) — never `pnpm test`, which runs the full Playwright suite.
4. Leave the worktree with only intended changes.
5. Finish with a brief handoff labelled **"claims to test, not facts"** containing:
   - summary of files changed and behavior implemented;
   - exact commands run and their exit status/results;
   - any known limitations, risks, or follow-ups noticed.
