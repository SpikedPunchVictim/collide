---
id: ts-0231-gg
kind: task
status: done
title: "Small fixes after the agent walkthrough"
owners: []
links:
  - { type: blocked-by, to: ts-0230-yq }
---

## Goal

The four small differences `ts-0228-dw` found, fixed.

## Success criteria

- The chip names reads and searches apart: an ask with one glob and one grep and no read does not say "2 files read".
  `afterEvent` (`app/src/ask/model.ts`) keeps the two counts and `readsWords` (`app/src/ask/chip.ts`) says both.
- A clicked example or suggestion puts its words in the Ask box before it asks (`app/src/ask/AskBox.tsx`), so the
  box never shows the earlier request while the new one runs.
- `TESTED.through` (`host/src/adapters/claude/version.rs`) is 2.1.332, the version `ts-0213-as`'s contract test
  passed on three of three (0.3).
- A Test whose agent made no answered tool call says so, and not that it did not reach the endpoint
  (`resultRows`, `app/src/settings/agents-model.ts`).

## Tests

- The chip words for reads only, searches only, both, and neither.
- Clicking an example sets the box's text and asks once.
- The range words and the in-range status for 2.1.332, and outside for 2.1.333.
- The Test row for no answered tool call.

### Built

- Chip words. `AskRun` (`app/src/ask/model.ts`) has `searches` beside `reads`. `afterEvent` counts a `tool_call`
  event of kind `read` as a read and of kind `search` as a search. That kind is the same for Claude (`Read`;
  `Grep` and `Glob`, from `ToolKind` in the Claude adapter's session) and for ACP agents (`read`, `search`).
  `readsWords` (`app/src/ask/chip.ts`) says each count only when it is not 0: "1 file read", "2 searches",
  "1 file read, 2 searches", and "no files read" for neither. `flagOf` is unchanged in effect: the no-read flag
  still waits for the end of the ask and still stays off after a search (it tests `reads` and `searches`).
- AskBox. `AskBox` (`app/src/ask/AskBox.tsx`): an example's click calls `askExample`, which sets the input's text
  to the example and then calls `onAsk` once.
- Range. `TESTED.through` (`host/src/adapters/claude/version.rs`) is 2.1.332, and its doc comment says why.
- Test row. `resultRows` (`app/src/settings/agents-model.ts`) takes its first rows from `reachRows`. A result with
  `endpoint_reached` false and no `first_tool_call_ms` is one row, "Made no tool call", in place of "Did not
  reach Collide's endpoint" and "No tool call". A result with a first tool call keeps both old rows. The wire
  carries enough: `first_tool_call_ms` is absent exactly when the agent made no tool call
  (`result_of` in `host/src/ask_test.rs`). No wire change.

Tests, by name. Red at runtime means it failed on the old code for the stated reason, with no stub:

- `app/test/ask-chip.test.ts`, "in the line of the chip": "says no files read when the ask neither read nor
  searched" and "counts reads alone" (both pass on the old code, as guards), "counts searches alone, and a glob and
  a grep are not a file read" (red: "2 files read" for two searches), "counts both" (red), "counts an ACP read and
  an ACP search as the same two things" (red). The no-read flag tests now sum `reads` and `searches`, so they fail
  on the old code too, for the missing field: a shape failure, not a behavior one.
- `app/test/ask-model.test.ts`: "have a line for a read of the agent, and count reads and searches apart, for Read,
  Grep and Glob" (red: 3 reads, not 1), "do not count a call of any other kind as a read" (red: `searches` is
  undefined).
- `app/test/agents-model.test.ts`: "say what did not happen, and that a cost was not reported" (red: the old rows),
  "an agent that finished and made no tool call says so, not that it did not reach the endpoint" (red), "an agent
  that called a tool and never reached the endpoint still says it did not reach it" (a guard, passes before).
  All ran against the old sources restored from HEAD: 12 failed, the 7 above and the 5 flag tests.
- `app/browser/fake-ask.spec.ts`: "an example puts its words in the box, and the box shows them while the ask runs"
  (red against the old `AskBox`: the box held "words typed before"). The existing "a Grep clears it" and "a Glob
  clears it" now expect "1 search".
- `host/src/adapters/claude/version.rs` unit tests: "the_range_starts_at_the_s1_release_and_includes_both_ends" and
  "a_version_and_the_range_print_as_the_queue_message_names_them" (red). `host/tests/adapters/claude/version.rs`:
  "the_top_of_the_range_starts_with_no_smoke_check_and_the_next_release_is_smoke_checked" (2.1.332 in range with no
  smoke check; 2.1.333 smoke checked and outside; red), and the range words in "the_status_names_the_tested_range"
  and "a_failed_smoke_check_refuses_naming_the_version_and_the_range_and_is_tried_again" (red).
  `host/tests/adapters/claude/agent_setup.rs`: the range words in "a_failed_smoke_check_refuses_the_phase_naming_the_
  version_and_range_and_the_queue_says_so" (red).

### Decisions for the owner

- A search clears the no-read flag, as before. The flag says "No files were read in this ask"; a grep reads files,
  and a glob shows the agent looked at the code. Alternative: raise the flag after a glob-only ask. Recommend the
  present rule: the flag is for a lens made from task text alone.
- "Made no tool call" is one row that stands for the first two. Alternative: keep "No tool call" as a second row.
  Recommend one row: the two said the same thing.
- A Test that made tool calls but none to the endpoint keeps "Did not reach Collide's endpoint". The result cannot
  tell a refused call from a call to another tool. Recommend leaving it: the failure row names the cause.
- The same stale-text defect is in `DescribeBox` (`app/src/ask/DescribeBox.tsx`): a clicked example asks without
  filling its input. Not fixed here: the item names the Ask box, and no fake-owner spec drives Describe examples.
  Recommend a small follow-up with its own test.
- Plan text to change, not edited: Part 0.3, "A tested version range", says the range runs "starting at 2.1.323 (S1)
  and 2.1.325 (S9's addendum)". Suggest "through 2.1.332 (`ts-0213-as`'s contract test, three of three)".

### Not done, by design

- The Describe example fix (above): no item yet.
- Fixtures that print 2.1.325 or 2.1.330 as the installed version are left as they are: both are in range, so
  every test that needs "in range" still holds, and every "outside" test uses 2.2.0 or 2.1.333.
