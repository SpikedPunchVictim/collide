---
id: sp-0014-mt
alias: S17
kind: spike
status: concluded
title: "S17: a message sent to Claude while it works"
owners: []
links: []
---
# S17: a message sent to Claude while it works

- **Date:** 2026-12-24
- **Question** (`ts-0555-ot`): when does Claude read a user message written to its stdin during a turn, and can one that
  arrives as it finishes be lost?
- **Answer:** it reads the message at the next step, after the tool call that is running. None of six was lost.
- **Conditions:** macOS 26.3.1, Claude Code 2.1.357, haiku, `-p` with stream-json both ways, `--replay-user-messages`,
  no setting sources, a throwaway folder. One session per case. `run.py` is the script.
- **Spend:** $0.0075 over 6 sessions.

## Measured

| Message sent | stdin after the first `result` | Read |
| --- | --- | --- |
| While the first of three tool calls runs | open | right after that call's result; same turn, one `result` |
| While the only answer is being written | open | after that answer's `result`, as a second turn |
| Between the last answer and its `result` | open | the same |
| After the `result` | open | as a second turn |
| While the only answer is being written | closed at once | the same second turn, then exit 0 |
| Between the last answer and its `result` | closed at once | the same second turn, then exit 0 |

- A running tool call is not interrupted: the message waited 12 s for it here.
- With `--replay-user-messages`, Claude prints the message back (`isReplay: true`) when it takes it up. That line is
  the "read" mark. Collide does not pass the flag today.

## What it means for `ts-0555-ot`

- `send_turn` is enough: write the message, show it as sent, and mark it read at its replayed line.
- The feed closes stdin at the first `result` (`agent_feed.rs`, `ask_to_close`). A message already written is still
  read, but its answer comes with a **second** `result`, so the phase must take its outcome from the last one.
- A message after stdin is closed has nowhere to go. Refuse it with the reason, and keep the person's text.

## Unmeasured

- A turn held on a permission request, more than one message at once, other models, and other agents.
