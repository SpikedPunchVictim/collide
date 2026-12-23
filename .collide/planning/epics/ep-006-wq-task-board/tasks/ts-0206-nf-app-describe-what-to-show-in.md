---
id: ts-0206-nf
kind: task
status: done
title: "App: Describe what to show in the filter bar"
owners: []
links:
  - { type: blocked-by, to: ts-0227-ch }
---

## Goal

A box in the filter bar turns the person's words into the bar's chips: an ask scoped to the Tasks page's view, answered
with `set_view`. The person keeps it, undoes it or saves it as a view. What a view cannot express, the agent says.

What exists.
- The filter bar, its chips, Advanced and Save as a view (`ts-0190-tz`, which leaves "Describe what to show" and its
  "From your words" chip to this stage).
- The ask path (`ts-0201-us`), `set_view` writing chips (`ts-0202-ab`), the chip, Undo and Save as View
  (`ts-0203-xn`).
- The mock: `askHtml` (the box), `parseAsk`, `runAsk`; note 16 (`notes-full.md`) and note 54.

What this adds.
- The box in the filter bar: "Describe what to show, in your words". It starts an ask with the ask agent (haiku by
  default), and the request Collide sends names the Tasks page's view and its expression.
- The window answers only `query` and `set_view` in a Describe ask, and refuses any other tool with "Describe what
  to show only sets filters; use Ask for groups".
- The result: the bar's chips with a "From your words" chip, the expression under Advanced and the count. Keep
  (the filters stay, the chip goes), Undo, and Save as View, as for any ask.
- A request a view cannot express, such as a comparison with the rest of the corpus (0.10): the agent's closing
  words show as its statement, marked unverified, beside the nearest view it set. No chip shows that the agent did
  not set. If it set nothing, the box says so with the text of 0.11.

## Success criteria

- Over a fake agent: a request becomes chips and the CEL they write, with the count.
- Keep, Undo and Save as View act as for any ask.
- A request a view cannot express shows the agent's statement and the nearest view, with no chip the agent did not
  set.
- A `show_groups` call in a Describe ask is refused and draws nothing.
- `pnpm test` passes.

## Tests

Write these first.
- `app/test/`: over a fake owner, the box, the chips, the CEL, the count, Keep, Undo, Save as View, the statement
  case, and the refused tool.
- `app/browser/`: one Describe ask over fake Claude through the bridge; the chips in the bar.

## Notes

- IMPLEMENTATION_PLAN.md:
  - Stage 6b: Describe what to show (revision 25; note 16); Success Criteria (Describe what to show). Part L.
  - 0.10: what a view can express. 0.11: the ask box's failure texts.
- Builds on `ts-0190-tz` (the filter bar), and names it.
- **Decision for the item, with a recommendation: how a Describe ask is narrowed.** Recommend the window: it
  refuses tools other than `query` and `set_view` for an ask it started from this box. The pinned line stays one
  line. Alternative: a second launch line with a shorter `--allowedTools`; it changes 0.3's pinned line.
- **Decision for the item, with a recommendation: how the request names the view.** Recommend a fixed preamble that
  Collide writes before the person's words: the view's name and expression, and "answer with set_view only; say
  plainly what a view cannot express". Alternative: a new field on `ask.start`; a wire change for one box.
- Area: `app/src/components/field/` (the filter bar), `app/src/components/ask/`, `app/src/ui/`, `app/test/`,
  `app/browser/`.
- Dependencies: none new.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test
  that runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to
  a temp root, as `host/tests/common/mod.rs` `TempRoot` does. A temp repository sets `GIT_CONFIG_GLOBAL` and
  `GIT_CONFIG_SYSTEM` to empty files. Keychain writes go through `MemorySecretStore` (`host/src/secret_store.rs`),
  never the login keychain. Browser tests run the installed Chrome with a temp profile (`app/browser/support/
  chrome.ts`), and the bridge's daemon on a temp root (`app/browser/support/world.ts`), with fake agents only. A test
  never stubs or bypasses a safety gate: the real-agent opt-in, the confinement probe, `env_clear`.
- Stage 6b item (revision 26 scope, split 2026-11-24). Items of Stage 6b run one at a time, in id order, because they
  share `app/`, `core`, `host` and the generated files. No builder runs `tauri build`.
- Nothing here runs a real `claude`, `opencode` or any model, or spends money.
- Owner decisions (2026-11-24): the owner took the recommendations at the split.

### Built

What changed (the area paths above are out of date; the real places are `app/src/filters/`, `app/src/ask/`, `app/src/ui/`
and `app/src/tasks/`).
- `app/src/ask/DescribeBox.tsx` (new): the box in the filter bar, "Describe what to show, in your words" with "Show it",
  four examples to try (the mock's), a status line with Cancel while its ask runs, and, when it set nothing, "That did
  not turn into a view." with the 0.11 text and the agent's closing words marked unverified. It is a function of the
  ask state.
- `app/src/ask/describe.ts` (new): `describeRequest`, the fixed preamble Collide writes before the person's words (the
  view's name and expression, and "answer with set_view only; say plainly what a view cannot express"). The name and
  expression are cleaned and cut. There is no new field on `ask.start`.
- `app/src/ask/controller.ts`: `describe(words, view)` beside `start`; both go through one `launch`. `lookup` tells the
  window an ask is a Describe ask.
- `app/src/ask/model.ts`: `AskKind` (`ask` or `describe`) on `AskRun` and `AskState`. A Describe ask's failure raises
  no red dot on the Ask button.
- `app/src/ask/AskBox.tsx`: the Ask box shows neither the failure nor the words of a Describe ask (the filter bar says
  them).
- `app/src/ui/call.ts` (`answerToolCall`, `AskLookup`, `DESCRIBE_TOOLS`, `DESCRIBE_REFUSAL`): a call from a Describe ask
  to any tool but `query` and `set_view` is refused with "Describe what to show only sets filters; use Ask for groups"
  before anything is dispatched, so nothing is drawn. An external client is not narrowed. The pinned launch line is
  unchanged.
- `app/src/filters/FilterBar.tsx`: a `describe` slot above the chips, and a "From your words" group around the Status
  and Only-these-tasks chips (the choices no group of the bar offers). `TasksPage.tsx` passes the slot, `App.tsx`
  builds the box with the Tasks page's view (name, or All tasks, and its `where`).
- `app/browser/support/ask-recordings.ts`: a `describe` recording for a look (pure data).

Tests, written first and run red.
- `app/test/describe-ask.test.ts` (request and preamble, `ask.start` params, narrowing, Keep, Undo, Save as View, the
  statement case, set nothing) and `app/test/describe-box.test.tsx` (the box, the Ask box beside it, the bar's slot and
  "From your words" group, the chip with the statement). Both failed first on the missing modules and exports
  (`describe.ts`, `DescribeBox.tsx`, `DESCRIBE_REFUSAL`).
- `app/browser/bridge-describe.spec.ts`: two tests over a real daemon and fake Claude. Fake Claude asks for groups
  (refused, no lens), sets a view, and says what a view cannot express. Failed first: no Describe box. The chips,
  the expression under Advanced, the count, the unverified words, Keep and Undo are checked.
- Some assertions (the CEL, the chip's words, Save as View) describe behaviour that already worked, so they passed as
  soon as the modules existed.

Checks.
- `pnpm typecheck`: passes.
- `cd app && npx vitest run`: 69 files, 1518 tests, all pass.
- `cd app && npx playwright test`: 256 passed, 0 failed (10.4 min). No existing spec was changed.

In the real window (`pnpm look start --app --recording describe`, stopped and removed after). The box and its chips
appear in the open bar; the agent's `show_groups` was refused and drew no lens; the chip showed the statement, the
expression, "2 of 12 tasks", the unverified words, Undo, Save as a view and Keep; the bar showed the expression under
Advanced and "Showing 2 of 12". Keep removed the chip and kept the filter. A second ask whose `set_view` changed nothing
gave "That did not turn into a view. the agent finished without changing the screen (3 tool calls, none changed
anything)" with the words unverified. A third ask, then Undo, brought the board back to 12 tasks. Console: no errors.

Decisions.
- The "From your words" group holds only the Status and Only-these-tasks chips, as in the mock, where it held the one
  choice the bar had no control for. A search or a category the agent sets shows in its own control.
- The chip above the Tasks page stays where it is, as for any ask; the box in the bar does not repeat it.
- One ask runs at a time across both boxes. A Describe ask's failure shows in the filter bar only.
- The preamble gives the view's own expression (its `where`), not the chips on top of it, since a `set_view` filter
  replaces those.

Reviewed. One fix: the line after a miss read "That did not turn into a view. the agent finished ..."; 0.11's texts
start in lower case, and some with a command's name, so `DescribeBox` puts them after a colon. Its assertion in
`test/describe-box.test.tsx` failed first. The narrowing holds for the window's life: `lookup` finds every run the
window started, and runs are never dropped. `pnpm typecheck` clean; `pnpm test` passed (Vitest 1518,
Playwright 256, plan pack 955, fixtures 519).
