---
id: ts-0228-dw
kind: task
status: ready
title: "Agent walkthrough: Stage 6b in the dev app"
owners: []
links:
  - { type: blocked-by, to: ts-0213-as }
---

## Goal

The coordinating agent walks Stage 6b through in the dev app, driving the real window with the dev drive channel
(`ts-0225`), and records what it found here. It covers what the dev app can show: the asks, Undo, snapshots, the
Agents page, Rotate and an external client, and a window closed during an ask. What only the bundled app shows, the
login keychain and the real window's close, and the owner's own judgement stay in `ts-0214-rz`.

Owner's decision (2026-11-29): `ts-0214-rz` is split. The agent runs this walkthrough with real Claude asks within
the cap below; the owner's check after it is short.

## Success criteria

- Ask the Field request on S6's fixture board and read the chip against the code for two groups; Undo.
- Save snapshot, quit the app, start it again, and open the snapshot.
- Ask "what should I work on next?" and read the lens.
- On the Agents page: add opencode as an ACP agent on a local model, and Test it; read each field's source; set a
  budget on the Claude entry and read the words for the ACP one.
- Rotate the token and connect an external client with the fresh snippet: one real `claude -p` that calls `query`,
  given the snippet's URL and header through `--mcp-config` and `--strict-mcp-config`. `claude mcp add` is never
  run, so no agent's configuration is written.
- Close the window during an ask and read the error. If the drive channel can only quit the app, record that, and
  the real window's close stays in `ts-0214-rz`.
- The record: each step's time, the errors, what did not match the plan or the mock, the spend, and the date. Each
  difference is fixed in its own item or carried.

## Tests

None: this is a walkthrough. It leans on the tests of `ts-0199-xz` to `ts-0212-km`.

## Notes

- **Owner's choice (2026-11-24, kept 2026-11-29): spend cap $0.50, time 60 minutes.** About six asks with haiku and
  one external `claude -p`, through the spend ledger; the ACP agent on a local model at $0.
- The local model is one the owner's running Ollama already has, by the owner's OK (2026-11-29). Nothing is pulled
  or downloaded, and the Ollama process is never started, stopped or changed.
- The app runs from `pnpm look start --app` on a temp root with S6's fixture board. Only the ask child gets the
  owner's `HOME` and `USER`, through the agent entry's `env`, as `ts-0212-km` does. Nothing touches the owner's
  boards, the login keychain or launchd. Screenshots are of the app window only, and none is committed.
- Area: this item's own text, and items for what it finds.
