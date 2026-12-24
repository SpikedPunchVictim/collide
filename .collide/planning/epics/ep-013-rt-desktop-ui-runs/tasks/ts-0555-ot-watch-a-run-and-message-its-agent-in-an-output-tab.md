---
id: ts-0555-ot
kind: task
status: done
title: "Watch a run and message its agent in an Output tab"
owners: []
links:
  - { type: blocked-by, to: ts-0545-ch }
---

## Goal

A run picked on the Overview has an **Output** tab: what its agent prints, as a terminal shows it, with the shared chat's
message box at its foot (owner, 2026-12-23). There is no other "Message the agent" button.

## Success criteria

- The tab follows the newest line until the reader scrolls back. It shows what the agent says, each tool call and its
  result's size, across the run's phases, with a line where a phase starts.
- A message reaches the running agent in the same session, and the output shows it as sent, then as read. It is the
  person's words and is never a permission answer.
- While a question waits, the box answers the question. While a permission waits, its card is above the output.
- A run that is over shows its output and no box. One waiting for review says to use Send it back.
- A run's own agent cannot message any run.

## Tests

- Host, with a stand-in agent: a note to a working phase, to one that waits, to one that just ended; a refused caller.
- One browser case: read, scroll back, send, see it read.

## Notes

- `run.intervene` is named in the protocol and not served. Measured in `sp-0014-mt`: Claude
  reads a message after the tool call that is running, and one sent as it finishes gets a second `result`. Pass
  `--replay-user-messages` for the "read" mark, and take the phase's outcome from the last `result`.
- `OutputPane.tsx` draws one phase's stream today, inside the run's details. Move it, do not write a second one.
  `ts-0508-vt` adds the text a call returned.
- Drawn in `docs/mockups/board.html`: Overview, a run, Output.

### Built (2026-12-24)

- `run.intervene` is served: the note goes to the agent's session between two of its steps, and the replay of it is the
  event `user_message`, which is the "read" mark. A phase that is over refuses it, and the box keeps the words.
- The outcome of a phase is that of its last turn, so a note that came as the agent finished is still answered.
- `src/runs/OutputTab.tsx` draws the phases' streams with the one that `OutputPane.tsx` had, moved and not copied.
