---
id: ts-0228-dw
kind: task
status: done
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

- Ask the Tasks request on S6's fixture board and read the chip against the code for two groups; Undo.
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

### Run

Run by the coordinating agent on 2026-11-29 from 10:43 to 11:15, on `pnpm look start --app --agent real` (haiku,
$0.05 an ask), driving the window with `pnpm drive`. Spend $0.061 of the $0.50 cap, counting the cancelled ask at its
$0.05 cap; about 32 minutes of 60.

| At | Step | Result | Took | Cost |
|---|---|---|---|---|
| 10:45 | Tasks ask, first try | failed: "Not logged in" (no `USER`) | | $0 |
| 10:46 | Tasks ask | pass: 4 groups over all 12 tasks; Undo | 23.2 s | $0.0037 |
| 10:51 | "what should I work on next?" | pass: 3 tasks marked, with a sound reason | 11.1 s | $0.0026 |
| 10:52 | Suggestion "tasks that would change the same files" | 4 groups, 10 tasks; bodies timed out | 38.4 s | $0.0040 |
| 10:56 | Save snapshot, reload, open it | pass | | $0 |
| 11:00 | Agents page, the Claude entry | pass, but 2.1.332 is "Outside the tested range" | | $0 |
| 11:01 | Add opencode as an ACP agent | pass; budget words as planned | | $0 |
| 11:04 | Test it on a local 7B coder model | confined; no tool call (the model) | 49 s | $0 |
| 11:09 | Test it on a local 8B model | no tool call within 180 s | 180 s | $0 |
| 11:12 | Rotate | pass | | $0 |
| 11:13 | External `claude -p` with the fresh snippet | pass: `query` once, 12 rows | 1.8 s | $0.0010 |
| 11:15 | Quit during an ask | pass: the child ended, the ask "cancelled" | 5.2 s | cap |

- The Tasks page chip, read against the fixture code for two groups (expiry, the data file): both true. One claim was
  off (that the list command reads the date logic); the words are marked unverified.
- The snapshot listed under "Snapshots, yours" after a reload and opened intact. A reload stood in for quit and
  start: `look` cannot start the app again on an existing root.
- As planned: the endpoint card's "Last call" for an ask and for "a client you run"; Clients seen "claude-code
  2.1.332 ... unverified"; "Opened a port on its last ask" naming opencode's own server.
- The window's Close is a native menu item with no id, which `drive.menu` cannot run; only `drive.quit`. After a
  quit there is no window to read an error in. The real close stays in `ts-0214-rz`.
- Neither local model called a tool under opencode's prompt; the ACP path held (MCP connected with 5 tools, and the
  probe found it confined). A model limit, not Collide's.

What differed, and where it goes:

- **Fixed in c5f310e:** `look --agent real` gave no `USER`; `look stop` after `drive quit` left the daemon running;
  the look never picked its board, so a Test said "no board is open" with the board on screen.
- **`ts-0229`:** opencode titled the session with its hosted small model: it sent the first prompt, Collide's fixed
  prompt and the request, to opencode's service, which refused it (401, no key). With `small_model` set to the local
  model nothing left. opencode's own log keeps the ask token in plain text; the token dies with the ask.
- **`ts-0230`:** the body query for 12 tasks timed out twice at 10 s: each `task.get` scans the whole board, about
  650 ms, one at a time.
- **`ts-0231`:** the chip says "2 files read" for one glob and one grep; the Ask box kept the earlier request while a
  clicked suggestion ran; 2.1.332 is outside the tested range though `ts-0213-as` passed on it; a Test says "Did not
  reach Collide's endpoint" for an agent that connected and called no tool.
- **`ts-0232`:** a drive edit of a field that saves on blur is not saved, since a background window fires no blur;
  the first drive call after an idle spell timed out.
- **Carried:** `look` starts the app again on an existing root.
