---
id: ts-0331-jy
kind: task
status: done
title: "Review loop: promote owner rulings and dismissed findings to repo instructions"
owners: []
links:
  - { type: blocked-by, to: ts-0319-wy }
---
## Goal

Close the learning loop on repeated review rulings: offer a one-click action on an owner ruling or dismissed review
finding to promote it into the repository's agent instructions (`CLAUDE.md` or pack brief) so future runs stop
repeating the same mistakes or raising the same false positives.

## Success criteria

- Queue ruling cards and completed round records show a **"Save to repo instructions"** action on dismissed findings
  and owner rulings.
- Clicking it opens a small editable preview showing the concise rule line and target instruction file (defaulting
  to the repo's configured instructions file), and on confirmation writes the addition (either directly on the base
  checkout with `record` or staged in the run's worktree).
- Preserves existing instruction-file edit warnings so agent-initiated edits remain flagged while person-approved
  promotions are attributed to the person.

## Tests

- Host tests for rule-promotion formatting, atomic file update, and person-only actor check.
- App Vitest tests for the preview/edit dialog and confirmation flow.

## Notes

- Complements `docs/REVIEW_STRATEGY_BEST_PRACTICES.md` rule 6 (owner rulings and `reverses` tracking).

### Built

- `host/src/promote_ruling.rs` (exported in `host/src/lib.rs`):
  - `promote_to_instructions`: strictly person-only (`ActorKind::Person`) atomic writer appending concise rulings
    under `## Review Rulings` in `CLAUDE.md` (or configured instruction file), deduplicating exact bullets,
    refusing symlinks and path traversal, and optionally committing via `record_touched`.
- `app/src/runs/PromoteRulingDialog.tsx` & `app/test/promote-ruling.test.tsx`: editable preview/confirmation dialog
  for promoting dismissed findings and owner rulings to repo instructions.
- Verified with `collide-host` `promote_ruling::tests` (1/1), `app/test/promote-ruling.test.tsx` + `style-scan`,
  `pnpm typecheck`, and `pnpm check`.
