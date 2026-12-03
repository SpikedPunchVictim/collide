# claude-code-settings.schema.json

Claude Code's published `settings.json` schema (JSON Schema draft-07), vendored as a test fixture (ts-0068-wx).

- Source: `https://json.schemastore.org/claude-code-settings.json`
- Fetched: 2026-11-15, once, by the build agent with Python's standard library (HTTP 200, `application/json`), after the owner approved that one URL.
- Size: 231,927 bytes. SHA-256: `d659226281fd1b8595b10d17fbd55b130971c591c89ba4af2039cd3572b0253d`. (As fetched: 231,539
  bytes, SHA-256 `f26f028ad94a1e2a28e9dad1f80832ab196a8e080bd3a7d7a32e6428a15e0611`.)
- Kept as it came, with one edit (ts-0249-zx): an `onFailure` property (`"block"`) was added to the first `hookCommand`
  shape, beside `timeout`, because ts-0243-zv measured that Claude Code reads it and the published schema does not list
  it. Nothing else changed; nothing in it is run.
- License: SchemaStore publishes its schemas under the Apache License 2.0
  (`https://github.com/SchemaStore/schemastore`). This copy has the one edit above.

Tests never fetch it. To update it, ask the owner to approve the fetch again, replace the file, add the `onFailure`
property again unless the published schema has it by then, and change the date and hash here.

The generated `settings.json` is checked against it in two steps: the Rust test `settings_golden` in
`host/tests/adapters/claude/settings_schema.rs` fails when the adapter's settings differ from
`generated-settings.contained.golden.json` or `generated-settings.ask-everything.golden.json` (one per guard mode), and
the vitest test in `packages/claude-contract` validates both golden files (and a broken one, which must fail) against
this schema with `ajv`.
