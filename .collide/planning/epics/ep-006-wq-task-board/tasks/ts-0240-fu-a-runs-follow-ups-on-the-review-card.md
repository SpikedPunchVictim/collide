---
id: ts-0240-fu
kind: task
status: ready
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
