---
id: ts-0297-jv
kind: task
status: done
title: "GitHub pack: setStatus through the Status field"
owners: []
links:
  - { type: blocked-by, to: ts-0296-av }
---

## Goal

`setStatus` on a Projects item writes the Status field, with a category mapped through `board.yaml`'s status
mapping, and a stale version is a `conflict` before the write.

What exists. `packs/github/src/apply.ts` `applyOp`: reads the issue before it writes, returns `conflict { current }`
when `params.version` differs from the read version, refuses a pull request, writes with `patch` and `post`, and
`writeRefusal` words a 403 or 404 by the classic token's scopes. `BY_NAME` maps the three status names and the
categories ready, done and dropped; `NO_STATUS = [backlog, active, review]` are refused for an issue ("GitHub has no
such status"). `core/src/board.rs` `GithubStatusMapping` says the first status listed under a category is the one a
category write sets. `PERSON_ONLY_SOURCES` in `host/src/daemon.rs` refuses a run's agent every `github` write.
`ts-0295-yc` gives the tasks (draft and issue in a project, the joined version).

What this adds (plan: Stage 6c, fourth bullet and criteria 1 to 3; 0.10, Versions and Writes).
- `setStatus` on a draft, or on an issue in a project when the new status is an option name or a category the mapping
  has a status for: a Projects write. `open`, `closed` and `not_planned` on an issue still close or open the issue
  by REST, as in Stage 5. A category with no status in the mapping is refused with words that name the fix ("map a
  status for `review` in `board.yaml`"). `NO_STATUS` stays for an issue that is in no project.
- The category write: the first status listed under the category in `status_mapping.github.categories`. A category op
  never writes an unmapped option (it is not in the mapping). A write by an option's own name is allowed, mapped or
  not (Decision 9).
- Before the write, the item is read again (GraphQL). If its `updatedAt` differs from the item half of
  `params.version`, the answer is `conflict` with the current task and nothing is written. The race window between
  the read and the write remains, stated in 0.10. The issue half of the joined version is checked for issue writes
  and `comment`, as in Stage 5.
- The write is one GraphQL mutation that sets the single-select option by the ids `ts-0293-cb` kept. The mutation's
  and the item's field names are inferred from GitHub's documentation, to check in the owner's live run. After the
  write, the item is read again for the new version, the task is built, and `note` is called so the poll does not
  tell it.
- `comment` on a draft is refused ("a draft item has no comments"). A draft has no issue half.
- A refusal by GitHub names the missing `project` scope for a classic token, as `writeRefusal` does for `repo`
  (reuse the words and `PROJECT_FIX`); a fine-grained token gets the words of `ts-0293-cb`.
- A status option the project no longer has (the mapping names it, the project does not) is refused with the option's
  name, not a GitHub error.
- A write that finds the item already in that status answers `ok` with no write, as the issue path does.

## Success criteria

- `setStatus` category `done` on a draft sets the first mapped `done` status on the fake, and the fake's item holds
  the new option; the answer's task has the new status and version.
- Same on an issue in a project; the issue itself is not closed (the plan names the Status field only).
- A stale item version gives `conflict` with the current task, and the fake saw no write.
- Category `review` with no mapping for it is refused naming `board.yaml`. A category op never writes an unmapped
  option, proved with a project that has one.
- A write by an unmapped option's own name succeeds.
- A classic token without `project` that gets a refusal: the words name `gh auth refresh -s project`.
- `comment` on a draft is refused; `comment` on an issue in a project posts as in Stage 5.

## Tests

Write these first.
- `packs/github/test/apply-stdio.test.ts`: the cases above; add the mutation route, a way to change an item behind
  the pack's back, and a write log to the fake.
- Red on today's code: a draft id is refused as not a repository issue.

## Notes

- From `ts-0296-av` (its Decision 7): after a Projects write, pass the watcher's `note` the held task (with the joined
  version), so the next project pass does not tell the write back as a change.
- From `ts-0295-yc`: an issue in a project has the joined version `<issue updated_at>|<item updatedAt>`
  (`joinVersion` in `project-items.ts`), and the Stage 5 write checks the issue's `updated_at` alone, so a `setStatus`
  or `comment` on such an issue reads as a conflict today. This item splits the join: an issue write checks the issue
  half, a Status write the item half.
- From `ts-0294-uv` (its Decision 6): the `setStatus` op's `status` enum lists only the Stage 5 three and the
  categories, so the op's own schema refuses an option's name before the pack sees it. Widen it: build the enum from
  the declared statuses, or make `status` a string checked by the pack. Record which under Decisions.
- Area: `packs/github/src/apply.ts` (and a new `packs/github/src/project-write.ts`), `packs/github/test/`.
- Projects automation that moves an item after Collide's close is not handled (plan 7, S11 names it for Stage 8).
- The test rule of Stage 5 applies: no test touches the real home, a real daemon, the keychain or the network.
- Owner decisions: the split's Decisions 4 and 9; build as recommended unless told otherwise.

### Built

Tests first, red at runtime before the code. On the unchanged `apply.ts`, `provider.ts` and `watch.ts`, 25 of the 26
new tests in `apply-stdio.test.ts` failed (a draft id was refused as "no issue to write to", an issue in a project
had its joined version rejected or went by REST). Two passed there and are guards: "state_reason goes only with
closed, for a Status write too" and "an issue the project does not hold still goes by Stage 5". The new `watch.test.ts`
test fails when `note` is called without the item and passes with it. All tests of the pack pass now.

- `src/project-write.ts` (new): `ProjectEnv` (the repos, origin, named projects, status field, mapping and `note`),
  `writeStatus` (resolve the option, read the item again, check the item half of the version, answer `ok` with no
  write when the item has that option, send the `SetStatus` mutation, read the item again, build the task, `note`),
  `optionOf` (a category word goes through `status_mapping.categories` to its first status; anything else is an
  option's own name; both are checked against the project's options), `writeRefusal` (the missing `project` scope for
  a classic token, `projectAccess` for a fine-grained one), `taskOfItem`, `madeOf`, `effectOf`, `refuse`, `plain`.
- `src/apply.ts`: `ApplyEnv` is now `ProjectEnv`. `applyOp` sends a draft id to `applyToDraft` (a `comment` is
  refused "a draft item has no comments" before any request; `setStatus` goes to `writeStatus`). For an issue id it
  reads the issue's items by GraphQL when projects are named, then sends a status that is not `open`, `closed` or
  `not_planned` and an issue a project holds to `writeStatus` (also when the repo is not one the board reads), and
  the rest to `applyToIssue`, the Stage 5 REST flow. `applyToIssue` checks the issue half of the version, and
  answers, notes and builds the conflict with the joined task when a project holds the issue.
- `src/project-items.ts`: `splitVersion` (the issue half and the item half of a joined version), the `Made` type.
- `src/projects.ts`: `sameProject`, `PROJECT_FIX`, `lacksProjectScope` and `projectAccess` moved here from
  `provider.ts`, so that the apply and the source check say the same words.
- `src/watch.ts`: `note(task, made?)`. With `made.item` the item the write left replaces the loop's copy, with
  `made.plain` the issue's plain task does, so a repo pass does not tell the old item back. Without `made` it is as
  before.
- `src/provider.ts`: `writing` passes the projects, status field and mapping; a board with projects declares a
  `setStatus` enum of the Stage 5 names, the categories and the options' names (`opsOf`).
- `test/support/fake-github.ts`: the `SetStatus` mutation route (sets the option, moves the item's `updatedAt`),
  `projectWrites` (the write log), `changeItem` (change an item behind the pack's back), `failProjectWrite` (answer
  every `SetStatus` with an HTTP status).
- Tests in `apply-stdio.test.ts`, all seen red as above: on a draft, "category done sets the first mapped status, and
  the task has the new status and version", "a stale item version is a conflict with the current task, and the fake
  saw no write", "the item is read again before the write, by GraphQL", "a category the mapping has no status for is
  refused with words that name board.yaml", "a category op never writes an unmapped option, though the project has
  one", "a write by an unmapped option's own name succeeds", "an option the project no longer has is refused with its
  name, by category or by its own name", "a draft already in that status answers ok with no write", "No status cannot
  be written, and a draft that is gone is refused", "a draft of a project the board does not name is refused, and
  nothing is asked of GitHub for it", "a comment on a draft is refused: a draft has no comments"; on an issue in a
  project, "category done sets the Status and does not close the issue", "a Status write checks the item half of the
  version, and the issue half is not its business", "a stale item half is a conflict ...", "a category with no mapped
  status is refused naming board.yaml, and the issue is not closed", "a write by an option's own name succeeds,
  mapped or not", "an issue already in that status answers ok with no write", "closed goes by REST as in Stage 5: the
  version it checks is the issue half", "a stale issue half is a conflict for an issue write, whatever the item half",
  "a comment posts as in Stage 5, and the answer holds the new joined version", "an issue of an unread repository
  held by a project takes a Status write and nothing else"; on GitHub's answers, "a classic token without project
  names the scope to add", "a fine-grained token gets the words of the project check", "another refusal is worded as
  GitHub said it, cut short, and the token is not in it", "a 401 of the write is the source's auth failure, told
  before the refusal". In `watch.test.ts`: "note with the item a write made keeps a repo pass from telling the old
  item back".
- Stage 5 and 6 tests changed, and why, both in `provider-stdio.test.ts`: "an apply on a draft is refused in words
  that say a draft has no issue, and writes nothing" is now "a comment on a draft is refused in words that say a draft
  has no comments, and writes nothing" (a `setStatus` on a draft is a Projects write now); "categoryStatus and the ops
  keep their Stage 5 form when projects are named" is now "categoryStatus keeps its Stage 5 form with projects, and
  setStatus also takes the option names" (the enum is wider by design). Every other Stage 5 test is unchanged.
- The GraphQL names of the mutation (`updateProjectV2ItemFieldValue`, `singleSelectOptionId`) and of its errors are
  inferred from GitHub's documentation, as the reads are, to be checked in the owner's live run (`ts-0302-kg`).

### Decisions for the owner

1. The `status` enum is built from the declared statuses (option a): a board with projects lists the Stage 5 names,
   the categories and every option's name; a plain board's declaration is unchanged. The alternative is a string that
   the pack checks, which would let a stale declaration write an option that was added later. Recommend (a): core
   validates the name before the pack sees it. If the owner prefers the string, the pack's own check is already there.
2. A category with no status in the mapping is refused for an issue a project holds too, and does not fall back to
   closing the issue by REST. So `done` on a held issue closes nothing until `done` is mapped. Recommend keeping this:
   a silent close would be the surprise the mapping rule exists to prevent. Plan text: "In a project, a category op
   writes the Status the board maps; `open`, `closed` and `not_planned` still change the issue."
3. A category word that is also an option's exact name with no mapping writes that option, as its own name.
   Recommend keeping it; the conflict is rare, and the board can map the category to settle it.
4. `No status` cannot be written: GitHub's clear-value mutation is a different one. Recommend a later item if the
   owner wants "clear the Status".
5. One extra GraphQL read for each apply on a board that names projects, also for a REST `closed`, to learn the
   option and the item's half of the version. Recommend keeping it: the answer must carry the joined version.
6. An issue in two projects takes the Status write in the first project that holds it (the order of the board).

- Reviewer (2026-12-08): took the Decisions as recommended; Decision 2 fits the owner's note 108 (a category writes
  only what the board maps). Re-ran the github pack's tests (338 pass). With the item half of the conflict check
  taken out, two were red; with `setStatus` back to the Stage 5 names, one was red (the changed enum test); restored.
  The Playwright failure in `fake-agents.spec.ts` is outside this item's files and passed alone.

### Not done, by design

- Clearing a Status value; a Status write on a pull request item (read-only, refused as in Stage 5).
- A write by a non-single-select field, or to a field other than the board's Status field.
- A check that catches a change landing between the read and the write: GitHub has no conditional write.
- The live check of the mutation's shape: `ts-0302-kg`.
- No Rust, wire type or `pack.yaml` change: `pnpm gen` was not needed.
