---
id: ts-0315-kp
kind: task
status: done
title: "Schemas: consolidate per-type schemas and generated TS into input/output bundles"
owners: []
links: []
---
## Goal

Consolidate the 432 per-type JSON Schema files in `schemas/` and 433 generated TypeScript files in
`packages/pack-sdk/src/generated/` into bundled Draft 2020-12 documents (`input.json` / `output.json`) and
compiled bundles (`input.ts`, `output.ts`, `index.ts`) with shared `$defs`. Keep all exported TypeScript names
(`<Name>Input` / `<Name>Output`) and in-memory Rust `Registry::render()` behavior unchanged.

## Success criteria

- `Registry::render_bundles()` in `core/src/schema.rs` emits `input.json` and `output.json` with every registered
  root listed under `properties`, shared deduplicated `$defs`, `additionalProperties: false`, and an assertion
  guaranteeing every registered root keeps its exact `schema_name()` in `$defs`.
- `core/examples/gen_schemas.rs` and `packages/pack-sdk/scripts/generate.ts` write only the bundled files
  (`input.json`, `output.json` and `index.ts`, `input.ts`, `output.ts`).
- `pnpm gen`, `pnpm typecheck`, `pnpm check`, `cargo test -p collide-core --test schema_pipeline`,
  `@collide/pack-sdk`, `fixtures/arch-plan-tests`, and `app/test/ui-tools-manifest.test.ts` all pass.

## Tests

- `core/tests/schema_pipeline.rs` (`bundles_contain_every_root_and_have_no_open_objects`,
  `committed_schemas_match_the_registry`, `fixture_schemas_match_the_registry`)
- `packages/pack-sdk/test/generated.test.ts`
- `app/test/ui-tools-manifest.test.ts`
- `fixtures/arch-plan-tests/test/{write,kinds,initialize}.test.ts`

## Notes

### Built

- `core/src/schema.rs`: added `Registry::render_bundles()` using one `SchemaGenerator` per contract (`input.json`
  for deserialize, `output.json` for serialize) while preserving `Registry::render()` for existing in-memory Rust
  tests and `collide schema`.
- `core/examples/gen_schemas.rs` & `packages/pack-sdk/scripts/generate.ts`: switched on-disk output to bundled
  `input.json`/`output.json` and `index.ts`/`input.ts`/`output.ts`.
- Shrunk `schemas/` from 3.0 MB (432 files) to 876 KB (2 files) and `packages/pack-sdk/src/generated/` from 2.1 MB
  (433 files) to 392 KB (3 files).
- Updated schema consumers in `core/tests/schema_pipeline.rs`, `packages/pack-sdk/test/generated.test.ts`,
  `app/test/ui-tools-manifest.test.ts`, and `fixtures/arch-plan-tests/test/{write,kinds,initialize}.test.ts`.
