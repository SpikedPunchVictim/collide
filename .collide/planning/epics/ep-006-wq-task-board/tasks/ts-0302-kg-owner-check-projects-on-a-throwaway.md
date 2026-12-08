---
id: ts-0302-kg
kind: task
status: ready
title: "Owner check: Projects on a throwaway project"
owners: []
links:
  - { type: blocked-by, to: ts-0301-qy }
---

## Goal

The Stage 6c checks that only the owner runs, against the real GitHub, on a throwaway Projects v2 project: that a
Status change made in Collide shows on github.com, what one poll costs and which interval to use, and which token
scopes and kinds work. It is also where the hand-written GraphQL fixtures of `ts-0292-qb` to `ts-0298-qa` are
compared with GitHub's real answers.

A build agent never runs it. It never touches the owner's real projects or repositories, never reaches the network,
never runs the real `gh`, never reads a token, never starts a daemon against the owner's data, and never runs
`claude`. The builder writes the command lines and a short checklist under `### Owner checklist`, from the code and
the Built sections of `ts-0291-ej` to `ts-0301-qy`, after those are done (as `ts-0177-hd` was written after
`ts-0176-ds`). The owner runs it and records the result here as owner judgement, with what was awkward.

Recommended to run after `ts-0177-hd` (nothing here waits on it): the scratch root, the `$SHELL` wrapper that
restores the real home for `gh`, the daemon environment and the token handed through `GH_TOKEN` in the daemon's
environment only are the same recipe, and that run shows whether the recipe works. Reuse its commands; do not
rewrite them.

The project is a throwaway of the owner's own (a user's project; an organisation's too if the owner has one),
made for the check and deleted after. It holds a draft item, an issue of a throwaway repository that is the board's
origin, an issue of a second throwaway repository, and a Status field with options for each category the mapping
names and one more the mapping leaves out. Never this public repo's issues or any real project.

## Success criteria

All owner-run.
- A Status change made in Collide (`collide task` `setStatus` with category `done`, and by an option's own name)
  shows on github.com within a few seconds; the same on a draft.
- A stale write (the item changed on github.com after Collide last read it) returns a conflict before the write,
  and github.com is unchanged.
- A classic token without the `project` scope fails at start with the message that names
  `gh auth refresh -s project`; with the scope it works. Record what GitHub does for: a classic token with
  `read:project` only (read and write), a fine-grained token with and without access to the project, and a project of
  a user versus one of an organisation. Anything recorded here that the plan did not state is new knowledge: write it
  down as such.
- A draft item shows as untrusted in the app and its key is `github:<owner>/projects/<n>/draft/<id>` with an id GitHub
  really gives; if the id does not fit the key's pattern, say so (a fix item).
- An option the mapping does not list shows under its own name in `backlog`, a category write never sets it, and the
  Queue names it with the fix.
- The cost of one poll is measured on a project of a stated size and the interval is chosen from it (see the
  measurement below). The number goes in this item, and a one-line follow-up changes the default of
  `projectsPollSeconds`.
- The fixtures match GitHub's real answers, or each difference is written down as a fix item. The names compared
  include: the query and mutation names, the fields read, the option ids, the `X-OAuth-Scopes` header on a GraphQL
  answer, the form of a rate-limit report, the draft id, the user-versus-organisation lookup, and the way GitHub
  words a missing scope.
- The Stage 6c items' own inferred statements (each "inferred, to check in the owner's live run") are each marked
  confirmed or wrong.

## Tests

None. The owner's run is the test.

## Notes

- From `ts-0295-yc`, also to check live: whether a project's `items` returns archived items (if so, the read should
  skip `isArchived` ones; file a fix item); what GitHub gives for an item whose content the token cannot see (the
  pack skips it); and every GraphQL shape the builders marked inferred (`node(id:)`, `items`, `fieldValueByName`,
  `issueOrPullRequest`, `projectItems`).
- The measurement. Pick a project with at least two sizes (a small one and one grown to a stated number of items,
  with how many of them are drafts). For each, with the daemon running and the pack at a long interval, record: the
  rate-limit remaining and its reset time before and after a fixed number of polls (the number of polls is the
  owner's), as GitHub's own report in a GraphQL answer says it (its shape is inferred); the time one poll takes; the
  number of GraphQL requests a poll made (the fake's request log is for tests only: read the pack's own debug log if
  it has one, else count from the interval and time). Then say what interval keeps the cost under a share of the
  limit that the owner is content with, and write the owner's choice with the figures that led to it. Do not pick the
  number before the measurement.
- Measurement is part of this one check, not an item of its own (the split's Decision 2): the cost depends on the
  queries of `ts-0295-yc` and `ts-0296-av`, which exist only once they are built, and until then the setting holds the
  placeholder default.
- Cost: no model, no real run; the check is free apart from the owner's time. Never needs `claude`.
- The test rule of Stage 5 applies to the builder who writes the checklist.
- Owner decisions: the interval, from the figures.

### Owner checklist

(Written by the builder after the items it follows are done. Outline for the builder, in the order of
`ts-0177-hd`'s steps: build the current main collide and daemon over a scratch root; make the throwaway project and
two throwaway repositories; write the scratch board's `board.yaml` with the projects, the mapping and `apiUrl`
unset; start the daemon with the token in its environment only; steps for each criterion above, with the command and
the expected line for each; the measurement steps; cleanup that deletes the project, the repositories and the scratch
root by exact path and signs out any token made for it; results table.)
