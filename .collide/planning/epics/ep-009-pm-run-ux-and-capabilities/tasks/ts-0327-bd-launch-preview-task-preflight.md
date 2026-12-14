---
id: ts-0327-bd
kind: task
status: done
title: "Launch preview: task quality preflight and success-criteria check"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Catch incomplete or under-specified tasks at Launch Preview *before* spinning up a worktree or spending tokens—most
importantly missing `## Success criteria` (which otherwise runs through the full build + review loop before halting
at `ACCEPTANCE → ASK`), broken links, or a drifted base ref.

## Success criteria

- Launch Preview runs a fast, deterministic preflight over the selected task(s) and displays clear warnings when:
  - `## Success criteria` is missing or empty (for workflows with an acceptance phase);
  - referenced `blocked-by` items are still open or links are broken;
  - the base branch is behind or detached.
- Offers an optional one-click **"Draft success criteria"** helper (using the ask agent / fast model) that proposes
  editable criteria for the user to apply before launching.
- Warnings never silently launch broken runs; the user can still explicitly override non-fatal advisories.

## Tests

- Core/host preflight unit tests covering missing success criteria, open blockers, broken links, and clean tasks.
- App Vitest tests for the Launch Preview preflight banner and draft-criteria flow.

## Notes

- Directly prevents wasted loops caused by rule 2 of `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` (acceptance without
  criteria always goes to `ASK`).

### Built

- `app/src/runs/preflight.ts`: pure deterministic task preflight analyzer (`hasSuccessCriteria`, `runTaskPreflight`,
  `draftSuccessCriteria`) checking missing/empty `## Success criteria` on review/acceptance workflows, open
  `blocked-by` items, broken links, and detached `HEAD`.
- `app/src/runs/LaunchDialog.tsx`: loads task body/links via `task.get` alongside `run.preview`, renders clear
  Preflight advisories, provides one-click **Draft success criteria** with inline editable textarea, and requires
  explicit acknowledgment before launching when advisories exist (blocking launch on detached `HEAD`).
- `app/test/launch-preflight.test.tsx`: 4/4 Vitest unit tests passing alongside `runs-ui`, `style-scan`,
  `pnpm typecheck`, and `pnpm check`.
