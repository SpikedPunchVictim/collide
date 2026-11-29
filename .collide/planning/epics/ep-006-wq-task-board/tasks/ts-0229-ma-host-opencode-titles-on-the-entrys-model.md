---
id: ts-0229-ma
kind: task
status: done
title: "Host: opencode makes an ask's title with the entry's model"
owners: []
links:
  - { type: blocked-by, to: ts-0228-dw }
---

## Goal

An ask through opencode sends the person's words to no model they did not choose. In `ts-0228-dw`, with a local
model as the entry's, opencode titled the session with its hosted small model: it sent the first prompt, Collide's
fixed prompt and the request, to opencode's service, which refused it with 401 (no key). A person logged in to
opencode would have sent every request there. With `small_model` set to the local model, nothing left.

## Success criteria

- For an opencode entry with a model, the configuration in `OPENCODE_CONFIG_VAR` (`host/src/adapters/acp/ask.rs`)
  holds `small_model` equal to the entry's model, beside the permission block of `OPENCODE_CONFIG`, unchanged.
- For an entry with no model, the configuration is the permission block alone, and the module docs say opencode then
  picks its own title model, which may be hosted.
- An entry whose `env` or `secrets` name the variable is still refused.
- The module docs say why `small_model` is set, and that opencode's own log keeps the ask's `Authorization` header
  in plain text; the ask token dies with the ask (0.2).

## Tests

- The configuration for an entry with a model, with none, and with a model holding a quote (built as JSON, not by
  joining text).

## Notes

- The walkthrough's second Test is the live evidence: `small_model` set in opencode's own file kept the title local.
  A live recheck uses the owner's Ollama only with the owner's OK again.

### Built

- `opencode_config` (`host/src/adapters/acp/ask.rs`): `OPENCODE_CONFIG` as it was for an entry with no model; for
  one with a model, the same block with `small_model` set to it, built as JSON. `acp_ask_launch` puts it in
  `OPENCODE_CONFIG_VAR`. The module docs, "opencode", say why, what an entry with no model leaves to opencode, and
  that opencode's log keeps the ask token in plain text.
- Tests in `host/tests/adapters/acp/ask_profile.rs`:
  `for_opencode_with_a_model_the_title_is_made_with_that_model_too` and
  `a_model_that_holds_a_quote_is_one_json_string_in_the_configuration`, both seen red at runtime against the old
  code (no `small_model`); `for_opencode_with_no_model_the_configuration_is_the_permission_block_alone`.
- No live recheck: the walkthrough's second Test is the evidence.
