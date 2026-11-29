---
id: ts-0207-en
kind: task
status: done
title: "Window: query at scale, fields, cursor and bodies"
owners: []
links:
  - { type: blocked-by, to: ts-0206-nf }
---

## Goal

`query` pages a large board under the MCP output cap: no body unless asked, `fields`, a cursor, and a body only by
id, cut at 2 KB. Over about 1,500 tasks, every page stays under 20,000 tokens.

What exists.
- `query` over the tasks the window holds, with `filter` and `limit` and no body (`ts-0202-ab`).
- S6's `query` (`src/agent/exec.ts`), which returned every row with its body.

What this adds.
- `fields` (the row's keys to return), `limit` from 1 to 500 (default 100), `cursor` in and `next_cursor` out.
- A body only when `fields` asks for it and the filter names at most 20 ids, cut at 2 KB with its full size shown.
  More than 20 ids with a body asked is refused with a text that names the limit.
- The page ends before its estimated size reaches 20,000 tokens, not at `limit`, and the cursor goes on.
- A hook for a caller whose untrusted bodies are withheld: no body at all, whatever `fields` says. `ts-0209-kb`
  sets it for a red agent.
- A deterministic fixture of about 1,500 tasks, made in the test.

## Success criteria

- Over about 1,500 tasks: no body by default; `fields` honoured; every page under 20,000 estimated tokens; the
  pages together hold every row once; no page nears Claude's 25,000-token output cap.
- A body by id is returned, cut at 2 KB, with its full size. 21 ids with a body asked are refused.
- A caller with bodies withheld gets none.
- A cursor from another filter, or a stale one, is refused with plain text.
- `pnpm test` passes.

## Tests

Write these first.
- `app/test/`: the paging walk over the fixture; `fields`; the body by id and its cut; the 21-id refusal; the
  withheld caller; a bad cursor; the size of each page by the estimate, and by a stricter count.

## Notes

- IMPLEMENTATION_PLAN.md:
  - 0.11: The five tools ("A page fits under the output cap"). 0.3: the MCP output cap. R5.
  - Stage 6b: Success Criteria (`query` at scale). Part L.
- **Decision for the item, with a recommendation: the token estimate.** Recommend the page's UTF-8 bytes divided
  by 3, a cautious count for English and JSON; the test also checks a stricter count of bytes divided by 2.5.
  Alternative: a tokenizer library; a new npm dependency, and an Owner's choice.
- **Decision for the item, with a recommendation: the cursor.** Recommend an opaque string holding the filter's
  hash and the last id, refused when the filter differs. Alternative: an offset; it skips or repeats rows when
  tasks change between pages.
- Area: `app/src/ui/` (the `query` tool), `app/test/`.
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

Where bodies come from. `task.list` never carries a body (`core/src/owner/task.rs`; the window's `Task` rows have
`body` unset). The drawer reads one task with the existing RPC `task.get` (`app/src/drawer/load.ts`), so `query` does the
same: no Rust, wire or schema change. The window reads the bodies before it answers (`serveTools`), and `answerToolCall`
stays a pure sync function that takes them in `CallContext.bodies`.

What changed.
- `app/src/ui/page.ts` (new): `PAGE_TOKENS` (20,000), `MAX_BODY_IDS` (20), `BODY_BYTES` (2048), `estimateTokens` (UTF-8
  bytes / 3), `cutBody` (cut at 2 KB on a letter boundary, with the full size), `cursorOf` and `readCursor` (an opaque
  base64url string of the filter's 32-bit FNV-1a hash and the last id; the filter's values are sorted before the hash, so
  the same choices in another order are one filter), `STALE_CURSOR`.
- `app/src/ui/validate.ts` (`queryOf`, `Query`, `QUERY_FIELDS`, `fieldsOf`): `fields` and `cursor` are read and checked.
  An unknown field is refused with the known ones listed.
- `app/src/ui/call.ts` (`answerQuery`, `pageRow`, `bodyOf`, `bodiesWanted`, `AskLookup`, `CallContext.bodies`): the page
  starts after the cursor's row, ends at `limit` or before its estimated size reaches 20,000 tokens (at least one row),
  and gives `next_cursor` when rows are left. The reply keeps `total`, `returned`, `more` and `rows`. `id` is always in a
  row. A body is a row's `body`, `body_bytes` (full size) and `body_cut`; `null` for a task with none. A body asked
  without ids, or for more than 20 ids, is refused with the limit named. `refusal` is exported.
- `app/src/ui/serve.ts` (`serveTools`, `readBodies`, `ToolsView.board`): a `query` that names `body` in `fields` and ids
  in the filter is answered after `task.get` for each id (in parallel); any other call is answered at once as before. A
  failed read, or no open board, is a plain refusal. `app/src/App.tsx` passes `board`.
- `app/src/ui/tools.ts` (`query`): `fields` (enum of the row keys) and `cursor` in the schema. The manifest
  `app/src-tauri/ui-tools-manifest.json` is regenerated with `pnpm gen:ui-tools` (the only generated file that changed;
  `pnpm gen` is the schema generator and was not needed). A second run changes nothing (same checksum).
- `app/src/ui/index.ts`: exports `AskLookup`, `bodiesWanted`, `refusal`.

The withheld-bodies hook is a flag on `AskLookup`, `bodiesWithheld`, beside `describe`, not a `CallContext` field. Why:
the ask is what knows its agent, and `ts-0209-kb` has to set it from the ask's agent (a red ACP agent), as 0.7 says; the
lookup is already how the window learns who a caller is. A client of the endpoint token is not an ask and is not
withheld here. A withheld caller that asks for `body` gets no body, no `body_bytes`, a `note` ("bodies are withheld
from this caller"), and is not refused for 21 ids, and the window reads no body for it.

Tests, written first and run red (28 of 34 failed: `fields` and `cursor` were unknown keys of `query`; the rest passed
or were rewritten after). `app/test/ui-tools-query-scale.test.ts` (new, 34 tests): the fixture of 1,500 tasks made in
the test; the paging walk (every row once, in order, with and without a filter); a page ends before 20,000 estimated
tokens though the limit is 500; every page under 20,000 by bytes/3 and under 25,000 by bytes/2.5; no body by default;
`fields`; the body by id, whole, cut at 2 KB, cut between letters, null; the 21-id refusal and the no-ids refusal; the
withheld caller; a cursor from another filter, garbled, stale, reordered filter, and one that survives a task added
before it (no offset); the window reading bodies by `task.get` over a `FakeOwner`, reading none when none is asked or
the caller is withheld, and the failure and no-board refusals.

Checks.
- `pnpm typecheck`: passes.
- `cd app && npx vitest run`: 70 files, 1552 tests, all pass (was 69 and 1518 before the item's 34).
- `cargo test -p collide-app --test manifest`: 6 passed (the embedded manifest is valid and under 120 columns).
- `cd app && npx playwright test`: 256 passed, 0 failed (9.5 min). No existing spec was changed.
- `pnpm gen:ui-tools` run twice: no change the second time.

Largest page over the fixture (1,500 tasks, `limit: 500`, 6 pages): 19,907 estimated tokens (bytes / 3) and 23,888 by
the stricter count (bytes / 2.5). Under the 25,000 cap, but the stricter count leaves about 1,100 tokens of room, which
is what 20,000 at 3 bytes a token allows by design.

Decisions.
- `id` is always in a row, even when `fields` leaves it out, so a page can be followed.
- The first row of a page is always kept, so a cursor always goes on.
- The reserve for the cursor and counts in a page's size is fixed (256 bytes for a cursor, an id of up to about 180
  bytes).
- The cursor hash is 32-bit FNV-1a: it tells filters apart, it is not a secret and no hash library is added.
- The body count of 20 is on the filter's ids (what the agent named), not on the rows of a page.
- `query` names no `trusted` key yet (the comment in `rowOf` pointed at it); it was not in this item's list.

### Reviewed

- `trusted`: 0.11's row lists it, but the window's `Task` has no trust level until the author is on the wire
  (`ts-0168-tq`), and no item puts the level in a `query` row. The comment on `rowOf` says so; carried to the next plan
  revision.
- The withheld hook reads the window's ask lookup. `ts-0209-kb` recommends the flag come in each request's `caller`
  instead; either way the one place to change is `withheld` in `call.ts`.
- The stricter count's 23,888 is what the owner's choice (bytes / 3 under 20,000) allows; kept as decided.
