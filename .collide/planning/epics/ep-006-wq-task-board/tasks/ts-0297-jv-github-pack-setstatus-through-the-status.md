---
id: ts-0297-jv
kind: task
status: ready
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
