---
id: ts-0295-yc
kind: task
status: done
title: "GitHub pack: read Projects items and drafts"
owners: []
links:
  - { type: blocked-by, to: ts-0294-uv }
---

## Goal

The pack reads the items of the named Projects into tasks: a full `list`, a `get` by id, draft items, the Status
option as the status, and the provenance. Reading only; no writes, no polling.

What exists. `packs/github/src/issues.ts` (`readIssue`, `taskOf`, `closedBefore`, `windowStart`) and `provider.ts`
(`list`, `get`, the 1000-per-listing cap as `Capped`, `failureOf`, `ID_PATTERN` and the `ID` regex in `provider.ts`
and `apply.ts`) read Issues over REST: key `github:<owner>/<repo>#<n>`, id `<owner>/<repo>#<n>`, `fields` `repo`,
`number`, `url`, `state_reason`, `launchable`, `launch_reason`, provenance `{ author, association }`, launchable only
for the origin repo. `list` is all-or-nothing. Core already counts a task with no association, or an unknown one, as
untrusted (`core/src/domain.rs` `trust_of`), so a draft needs no core change. `ts-0293-cb` and `ts-0294-uv` give the
project lookup and the declared statuses; `ts-0292-qb` the GraphQL fake.

What this adds (plan: Stage 6c, first two bullets; 0.9; 0.10, Versions and the GitHub row).
- `list` also pages through each named project's items by GraphQL, with their field values: the Status option, the
  title, the content (an issue, a pull request or none for a draft), and `updatedAt`. The page size and the cap
  follow Stage 5's rule: a project over the cap is a stale source with a reason (cause `other`), nothing partial.
  The cap number is Stage 5's 1000 per listing, unless the owner's live run says GitHub allows less (inferred).
- A draft item is a task: key `github:<owner>/projects/<n>/draft/<id>`, id `<owner>/projects/<n>/draft/<id>`, kind
  `draft`, `title`, `body`, status the Status option (an item with no value is `No status`, declared by
  `ts-0294-uv`: Decision 8).
  `provenance` has the draft's creator as `author`
  and no `association`, so core counts it untrusted. Whether GitHub gives the draft's `<id>` in a form that fits the
  key's pattern is inferred, to check in the owner's live run. `idPattern` and `shortIdPattern` are widened to take
  both forms, and the `ID` regexes in `provider.ts` and `apply.ts` too. Nothing else about the key changes.
- An issue or pull request that is an item of a named project is not a second task: it is the Stage 5 task of that
  issue (same key and id), and its status is its Status option in the first named project that holds it (Decision
  4; owner, 2026-12-08). Its `fields` add `project` (`<owner>/projects/<n>`) and `project_status` (the option name). An
  issue in a project of a repo that is not in `board.repos` is read from the project, and is launchable only if its
  repo is `board.origin`, as for any issue.
- `version`: the issue's `updated_at` joined to the item's `updatedAt` for an issue in a project, the item's
  `updatedAt` for a draft (plan 0.10, Versions; the item's `updatedAt` is marked inferred there). Core treats the
  version as an opaque string (no comparison in `core/src`). The builder writes the join as a function, and
  `ts-0297-jv` splits it.
- `get(id)` answers the same task `list` does, by one GraphQL read of the item; a deleted or unknown id answers none.
- A project that cannot be read fails the whole `list` with the cause classes of Stage 5.

## Success criteria

- `list` over a fake project with a draft, an issue of an origin repo and an issue of another repo returns three
  tasks with the keys, ids, kinds, statuses, `fields` and versions above; the draft's `provenance.association` is
  absent and `trust` of a view over it is `untrusted`.
- An issue in two named projects takes its status from the first listed; an issue in none keeps `open` or `closed`.
- Paging over three pages returns each item once; a project over the cap is stale, not short.
- `get` returns what `list` returned for a draft, for an issue in a project, and none for a removed item.
- The Stage 5 issue tests stay green; a draft key is accepted by the id patterns and an issue key still is.

## Tests

Write these first.
- `packs/github/test/issues.test.ts` and `provider-stdio.test.ts`: the cases above on the fake and its project table
  (add items, drafts, field values, pages, a cap case to the fake).
- A fixture file for a project of three items; hand-written, with `acme/shop` and `acme/api`.

## Notes

- Area: `packs/github/src/provider.ts`, `issues.ts`, a new `packs/github/src/project-items.ts`, `apply.ts` (the `ID`
  regex only), `packs/github/test/`.
- Draft items cannot be launched: `launchable: false` with a reason "A draft item has no issue to launch from".
  The words are the builder's; keep them short.
- A trust mark in the app for a draft is `ts-0300-rw`; this item only makes the data right.
- `PERSON_ONLY_SOURCES` already refuses a run's agent every `github` write, drafts included (Stage 9 revisits).
- The test rule of Stage 5 applies: no test touches the real home, a real daemon, the keychain or the network.
- Owner decisions: Decision 4 is the owner's (2026-12-08): one task per issue, its status the first named
  project's Status option. Decision 8 ("No status" is backlog) is taken as recommended.

### Built

Tests first; red at runtime before the code: 21 tests of `provider-stdio.test.ts` (the new Stage 6c section: draft,
origin and other-repo issues, two projects, no project, three pages, the cap, `get` for a draft and an issue, the four
failure classes, the writes refused on a draft, the id patterns) and the whole of the new `issues.test.ts` cases (the
module did not exist). Some of the older Projects-only tests were changed for the fuller fake (see below).

- `src/project-items.ts` (new): the GraphQL reads (`ProjectItems` in pages of 100, `ProjectItem` by node id,
  `IssueItems` for an issue and the items that hold it), `draftTask`, `heldTask`, `projectTasks`, `joinVersion`, the
  draft id pattern and `ProjectCapped` (over 1000 items, no partial list).
- `src/provider.ts`: `list` reads the repos, then each found project in the board's order, then overlays them; the
  watcher is seeded with the REST tasks only. `get` answers a draft id, an issue of a read repo (with its project's
  option when a project holds it) and an issue of an unread repo that a project holds. `reading` takes a function that
  maps a failure to the stale cause, so a project failure uses the Stage 5 classes and names the project. The id
  patterns widen only when the board names projects; `INITIALIZE_RESULT` is unchanged.
- `src/apply.ts`: a draft id is refused ("A draft item has no issue to write to") before the issue pattern is tried.
- Small exports in `statuses.ts` (`categoryOf`, `Mapping`), `projects.ts` (`isRecord`, `shapeError`), `api.ts`
  (`classOfErrors`).
- Test support: the fake answers `ProjectItems`, `ProjectItem` and `IssueItems` (`itemsOf`, `draftItem`, `manyDrafts`,
  `shopProject`); fixtures `project-items.json` (new, three items) and `project-small.json` (items in full shape).
  The Projects-only tests and the stale-then-recheck test of `provider.test.ts` now see the project's items in `list`.
- Version of a task in a project is `<issue updated_at>|<item updatedAt>`; of a draft, the item's `updatedAt`.
  Draft id is the item's node id.

Gates (one pass after the last edit): the github pack suite 290/290, `pnpm typecheck`, `pnpm build:packs`, and
`pnpm build:packs --out` into a `mktemp -d` folder (removed by exact path; its files are read-only, so `chmod -R u+w`
on that folder came first). No Rust changed: the cargo gates were not part of this item's change.

### Decisions for the owner

- **A project issue's writes conflict until `ts-0297-jv`.** The version is a joined text; the Stage 5 write checks the
  issue's `updated_at` alone, so a `setStatus` or `comment` on an issue in a project can read as stale. Recommend
  leaving it: `ts-0297-jv` splits the join.
- **The repo poll can flip a project issue's status or version** back to the plain issue's until `ts-0296-av` makes the
  watcher read the projects. Recommend leaving it for that item.
- **An item whose content GitHub redacts (no access) is skipped silently**; so is an archived item's absence, which is
  not handled (an archived item is still read if GitHub returns it). Recommend leaving both; say so if you want a
  notice.
- **Limits:** labels are read to 50 and assignees to 20 per item, `items(first: 100)` per page, 1000 per project. A
  project over 1000 is a stale source with cause `other`.
- **`project_status` is `No status` for an item with no value**, as is its `state.status`.
- **A closed issue outside the REST window, held by a project**, is built from the project's content, so it shows with
  the project's option, not `closed`.
- **The GraphQL shapes are inferred** (`node(id:)`, `items`, `fieldValueByName`, `__typename`, `issueOrPullRequest`,
  `projectItems`) to check in the owner's live run (`ts-0302-kg`).
- **`list` of repos and projects is one all-or-nothing read**: a failure of one project fails the whole list.
- Plan sentence: Stage 6c says `apply.ts` gets "the `ID` regex only"; it gets the draft check too, so a draft write is
  refused in words rather than as "not a GitHub issue id". Suggest the plan say so.

- Reviewer (2026-12-08): took the Decisions as recommended. The two gaps are carried as notes into the items that
  close them (the repo poll into `ts-0296-av`, the joined version into `ts-0297-jv`); archived and hidden items and the
  inferred shapes into `ts-0302-kg`. Re-ran the github pack's tests (290 pass); with the project overlay taken out of
  `projectTasks`, three were red; restored.

### Not done, by design

- Writes to a project item (the Status option, and the split of the joined version): `ts-0297-jv`; a draft write is
  refused.
- The watcher does not read projects: `ts-0296-av`.
- The trust mark in the app for a draft: `ts-0301-qy`.
- Live GitHub shapes: `ts-0302-kg`.
