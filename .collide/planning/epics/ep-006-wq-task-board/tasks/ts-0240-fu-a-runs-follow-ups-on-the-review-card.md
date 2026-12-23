---
id: ts-0240-fu
kind: task
status: done
title: "A run's follow-ups on the review card, and Keep before Accept"
owners: []
links: []
---

## Goal

In run 1 of `ts-0223-mx` the agent filed a follow-up with `collide task create` (`ts-0239-tb`). A run agent's create
goes to the private root (0.10, Follow-ups): `planning/` in the plan pack's data folder under the daemon's root, in no
branch and no diff. The Loop page's review card (`Queue.tsx`, `app/src/loop/`) shows the diff and Accept, so the
follow-up was not seen at review and the owner took it for lost. The owner (2026-12-01): "Accept should warn if there
were any plan related files created in that branch. It should list them, and show a brief description of them, and
ask the user if they want to carry these items back to the main branch." The owner chose a list on the review card
now; Stage 9a's "Follow-ups on review" replaces it.

## Success criteria

- A finished run's review card has "Follow-ups (n)" when the run left any, and no such section when it left none.
  They are the items in the private root whose `run` is this run, and the plan items the run's branch adds under the
  board's planning folder. Each line has the id, the title, and a brief description: the first line of the item's
  Goal, or of its body when it has no Goal, cut to one line.
- A private follow-up has "Keep in the plan". It calls the plan pack's `move` op (Keep) as the person: the item moves
  to the shared root of the checkout, in its epic's folder, under its id. The line then says where the file is and
  that it is not committed. A refused move shows the daemon's words and changes nothing.
- A plan item the branch adds says "Comes with Accept": the merge brings it, as any file on the branch.
- Accept with a private follow-up not yet kept asks first, in the card: "This run filed n follow-ups that are not in
  your plan." with "Keep them and accept", "Accept, leave them private" and "Cancel". No merge call goes out until a
  choice is made; Cancel makes no call.
- Discard says that the follow-ups stay private: they are not in the worktree, and discard leaves them.
- A sent-back run's card lists the follow-ups of the whole run, its earlier rounds included.

## Tests

- App unit (`app/test/loop-view.test.tsx`, `app/test/loop-page.test.ts`, the loop world in `app/test/support/`): a
  run with one private follow-up and one plan item added on its branch lists both with their descriptions; Keep calls
  `move` with the id and the version read; Accept with an unkept follow-up shows the question and makes no merge call;
  each of the three answers makes the calls it names; a run with none has no section.
- Host or pack, if the builder adds a way to ask for a run's items: its test, against the fake daemon root only.
- Browser, fake owner: a fake run with a follow-up shows the list; Keep, then Accept; the calls carry the id.

## Notes

- How the page finds the items is the builder's choice, said in Built. What exists: the provider lists private items
  with the main checkout's; a run agent's create writes `run: "<run id>"` in the item's front matter; `move` is the
  plan pack's Keep op, and the daemon refuses it from a run's agent, not from the person. A scratch task (the Loop
  page's prompt run) is no plan item, so the follow-up has no `raised-by` link (`ts-0239-tb` has `links: []`):
  match on `run`.
- Keep leaves the moved file uncommitted in the checkout; committing it is Share's `record`, not part of this item.
- Stage 3c's Loop page. The owner's rule (warn at Accept, list with a description, ask to carry) goes into Stage 9a's
  "Follow-ups on review" at the next plan revision.
- No new dependency. No real `claude` in tests; the test rule of `ts-0214-rz`'s Notes holds.

### Built

No Rust changed, so no `pnpm gen` and no host test. Everything is in the app.

- New `app/src/loop/follow-ups.ts`. `readFollowUps` finds a run's follow-ups in two parts, each with its own error:
  `runsOfBranch` (`run.list` for the task, the runs that share this run's workspace), `itemsOfRuns` (paged `task.list`
  with the filter `has(fields.run) && fields.run in [...]`, and `task.get` for each body), and `addedOnBranch` (the
  files `run.diff` says were added, with a plan file name; each is confirmed by `task.get` with `checkout` set to the
  run's workspace, and counts only when the item's path is that file). `briefOf` takes the first line of the Goal, else
  the first line of the body, cut at 120 characters. `keepInPlan` calls `task.apply` with `move` and the version read.
- `types.ts` has `FollowUp`. `state.ts` holds `followUps`, `followUpsProblem` and `askingAccept`, with the actions
  `accept_asked` and `accept_cancelled`. Asking Accept clears a pending discard question, and the reverse.
- `loop.ts`: `accept` asks when the item is the review and a private follow-up is not kept (`unkept`), and sends
  nothing. New `acceptLeavingPrivate`, `keepAndAccept` (keeps each in turn, stops at the first refusal, then accepts),
  `cancelAccept` and `keepFollowUp`. `sync` reads follow-ups only while a review item waits on the run.
- `words.ts` has the question, the changed-item words and the discard note. `Queue.tsx` has the `FollowUps` list on the
  review card, the three-button question and the discard note. `LoopPage.tsx` passes them through.
- Test support: `loop-world.ts` answers `task.list` with an empty listing by default. `field-world.ts` honors
  `checkout` in `task.get` and fakes `move` (refused, conflict on a stale version, or moved with its new path).
  `cel-lite.ts` reads the `fields.run` filter. `worlds.ts` has the world `run-follow-ups`.
- Tests: `app/test/loop-page.test.ts` (the describe "the follow-ups of a run on the review card (ts-0240-fu)", with
  the nested "Keep in the plan" and "Accept"), `app/test/loop-view.test.tsx` (the same describe name), and the browser
  spec `app/browser/fake-follow-ups.spec.ts` (six tests).
- Red at runtime: with the new functions stubbed to the old behavior (no read, Accept sending at once, no section),
  22 new tests failed on their assertions: 15 in `loop-page.test.ts` (the listing, the filter and lookup calls, the
  other-run and sent-back cases, the read failure, the Keep calls, result, refusal and conflict, the Accept question,
  "Keep them and accept" and the refused keep) and 7 in `loop-view.test.tsx` (the lines, Keep and "Comes with Accept",
  the kept line, the problem text, the question for two and for one, the discard words). The "none" cases, Cancel,
  "leave them private" and the confirmation accept passed against the old behavior, as they should.
- Review fixes. `LoopController.accept` in `loop.ts`: on a review item that is not the card's run, it opens that item
  as the card first (`openItem`, which reads that run's follow-ups), then asks or accepts by those. If the open fails
  it stops, with the daemon's words shown. Tests in `loop-page.test.ts`, describe "Accept": "Accept on another run's
  review ignores the card's private follow-ups and accepts it" and "Accept on another run's review asks about that
  run's own private follow-ups", both seen red at runtime before the fix (the first sent nothing, the second
  accepted at once). The diff cap: `unlistedPlanItemsWords` in `words.ts` and a note in `Queue.tsx`'s `FollowUps`,
  shown when `run.diff` has `more > 0`, with or without follow-ups. Tests in `loop-view.test.tsx`: the note for 4
  files, the singular for 1 (with no follow-up), and no note when the diff is not capped; the first two seen red.
- The browser spec was written and typechecks, but I could not run it: in this environment Playwright's Chrome is
  killed at launch (`kill EPERM`), and the existing `fake-budget.spec.ts` fails the same way. Run it in your gates.

### Decisions for the owner

- No new daemon method. The listing uses `task.list` with a CEL filter on `fields.run`, which the plan provider
  already reports for private items. Branch-added items come from the `run.diff` file list, confirmed by `task.get`
  in the run's workspace. Alternative: a `run.items` method that does both in the daemon. Recommend the page's way
  until a second caller needs it. Limit: `run.diff` is capped, so a branch that adds past the cap may list fewer.
- A send-back is a new run id on the same workspace, so "one run id across its rounds" does not hold. The page
  matches the runs of the same task and workspace instead. Recommend keeping it, and fixing the brief's wording.
- An item the branch adds and the run agent filed cannot both be, since the agent's `create` goes private. If a
  private item and a branch item share an id, both are listed. Recommend leaving it.
- A refused or failed keep inside "Keep them and accept" stops there: nothing is accepted, the card reloads and shows
  the daemon's words. Alternative: accept the rest. Recommend stopping, as the person asked for both.
- A read failure shows "Collide could not read the follow-ups" and Accept then goes as before, without a question,
  since an unknown set cannot be asked about. Alternative: refuse Accept. Recommend as built, as a failed read should
  not block a merge.

- Accept on a review that is not the card's: it opens that item as the card, then asks or accepts. Alternative: read
  that run's follow-ups without moving the card. That needs the board, task and diff of a run the page is not
  following, so it repeats `sync`. Recommend opening it. The Queue's own rows show Accept only for confirmations
  today (a review row has Open), so the guard is for the controller, which any caller can reach.
- A capped diff says "The branch changes N more files than Collide lists; plan items among them are not shown." The
  list is not completed by a second call, since the daemon has no way to ask for the rest.

### Not done, by design

- Committing a kept item: Share's `record`, as the item's Notes say.
- The plan text for Stage 9a's "Follow-ups on review" is the owner's, at the next plan revision.
- Follow-ups on the Queue's own cards and the Tasks page: not part of this item.

Coordinator's review fixes: Accept on a review that is not the card's asks about that run's own follow-ups, and a
capped diff says plan items may be missing (both under Decisions). Gates: Rust, typecheck, build, checks and the app
unit tests green. The browser specs, `fake-follow-ups.spec.ts` included, did not run here: the installed Chrome would
not start (`kill EPERM` at launch). They run in CI and again here once Chrome starts.
