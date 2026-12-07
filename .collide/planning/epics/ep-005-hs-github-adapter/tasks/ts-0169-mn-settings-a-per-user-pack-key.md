---
id: ts-0169-mn
kind: task
status: done
title: "Settings: a per-user pack key, for the gh account"
owners: []
links:
  - { type: blocked-by, to: ts-0168-tq }
---

## Goal

A pack can declare a setting that is per user, so the `gh` account and the API address of the GitHub pack live only in
the person's own settings, never in the repo's. Plan section 0.7 says source accounts are per user by nature.

What exists. `core/src/settings_registry.rs` marks some of Collide's own keys `per_user`. In
`core/src/settings_layers.rs`, `read_file` skips the repo-file refusal of a per-user key for Collide's own keys only
(`COLLIDE_SETTINGS`), and `repo_file_refusals` in `core/src/settings.rs` takes a `ConfigFile` and knows only those keys.
A pack key is read by `read_section`, which pushes it as a `Set` with the origin of the file it came from. `check_set`
matches on `set.origin` (`Origin::User | UserBoard if info.repo_only`, `Origin::Profile(profile) =>
check_profile_key`), and `check_profile_key` already refuses a per-user key in a repo profile
(`ProfileSource::Repo`). A pack's setting under `config:` carries `secret`, `overridable` and `repoOnly`, read in
`key_infos` and checked in `core/src/pack_check.rs` (each a boolean, `repoOnly` excludes the other two). `key_infos`
sets `per_user: false` for every pack key. There is no `perUser` flag and no account key anywhere. `collide config get`,
`set` and the layers' origin report are built (`host/tests/config_get.rs`, `config_set.rs`, `config_command.rs`).

What this adds.
- `perUser: true` beside the schema keywords of a pack setting. `pack_check.rs` reads it as a boolean, a non-boolean is
  a problem, and `perUser` with `repoOnly` is a problem naming both flags (`secret` may go with `perUser`).
  `core/src/pack.rs` `SchemaObject`'s description lists it, and the schema of `pack.yaml` is regenerated.
- `key_infos` sets `per_user` from the flag. In `check_set`, an arm `Origin::Repo if info.per_user` refuses the key
  with a problem that names the key and says it is per user, the same words as a Collide key's (read them from the
  existing refusal and reuse them). A per-user pack key in a repo profile is already refused by `check_profile_key`;
  a test shows it. The user's own file sets it, and `collide config get <pack>.<key>` reports its value and the layer it
  came from.
- No GitHub key is declared here. `ts-0172-xc` declares `account` and `apiUrl` as per-user keys of `collide/github`.

## Success criteria

- A pack with `perUser: true` on a setting passes `check_pack`. With `perUser: "yes"`, or with `repoOnly: true` beside
  it, it fails with a problem that names the setting and the flags.
- That setting in the repo's settings file, or in a profile of the repo, is a settings problem naming the key; the
  value is not applied. The same value in the user's file is applied and `collide config get` shows it and its origin.
- Every setting of `collide/plan` is unchanged, and a key without the flag behaves as before.
- The generated schema of `pack.yaml` accepts the flag and still refuses an unknown one.

## Tests

Write these first.

- Pack-check cases in `core/tests/pack_manifest.rs`, beside the existing flag cases: accepted, non-boolean, with
  `repoOnly`, with `secret`.
- Settings-layer tests in `core/tests/settings_layers.rs` with a fixture pack that has a per-user key: repo file
  refused, repo profile refused, user file applied, an unset key absent. `core/tests/settings_registry.rs` is where a
  registry-level case goes if one is needed.
- `host/tests/config_get.rs` and `config_set.rs` extended with that fixture pack: the origin report names the user's
  file; `config set <pack>.<key>` writes only the user's file. (The key form of a pack key is `<pack name>.<key>`,
  for example `collide/plan.layout`; no existing test of `config set` uses one, so this adds the first.)
- The schema drift check that already guards `pack.yaml`'s generated schema.

## Notes

- Area: `core/src/pack.rs`, `core/src/pack_check.rs`, `core/src/settings_layers.rs`, the generated `pack.yaml` schema,
  `host/tests/`, `core/tests/`.
- The test rule: no test touches the real home, real launchd, a real daemon, the keychain or the network. Each test that
  runs the `collide` binary clears the environment (`env_clear()`) and sets `HOME` and `COLLIDE_DAEMON_ROOT` to a temp
  root, as `host/tests/common/mod.rs` `TempRoot` does. Settings files are fixtures, never the owner's own
  `settings.json`. A temp repository sets `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` to empty files.
- A user profile still needs `overridable` to set a pack key (`check_profile_key`, `ProfileSource::User`); that is not
  changed here.
- Stage 5 items run one at a time, in link order. Nothing here runs a real `claude`. No dependency is added.
- Owner decisions: none recorded yet. The recommendations stand until the owner answers at the split.

### Built

Core:
- `core/src/setting_value.rs`: `SETTING_FLAGS` holds `perUser`, so a setting's schema may carry it at the top.
- `core/src/pack_check.rs`: `perUser` is read as a boolean (`ManifestError::NotABoolean`), and `perUser: true` with
  `repoOnly: true` is `ManifestError::RepoOnlyConflict` with `flag: "perUser"`; its text names the setting, `repoOnly`
  and `perUser`. `secret` with `perUser` passes.
- `core/src/pack.rs`: the descriptions of `SchemaObject` and `PackManifest.config` list `perUser`. `pnpm gen` was run:
  `schemas/PackManifest.{input,output}.json` and `packages/pack-sdk/src/generated/PackManifest.{input,output}.ts`
  changed in those two descriptions only.
- `core/src/settings_layers.rs`: `key_infos` sets `per_user` from the flag. `check_set` has an arm
  `Origin::Repo if info.per_user` that refuses with `RepoFileRefusal { key }.to_string()`, the text a per-user key of
  Collide's own gets in the repo's file. The repo-profile refusal (`check_profile_key`) is unchanged.

Fixtures and tests:
- `fixtures/manifests/invalid/setting-per-user-not-boolean.yaml` and `setting-per-user-repo-only.yaml`, in the
  `INVALID` table of `core/tests/pack_manifest.rs`.
- `core/tests/pack_manifest.rs`: `a_per_user_setting_loads_with_or_without_secret_and_the_flag_is_kept`,
  `a_per_user_flag_must_be_a_boolean`,
  `a_per_user_setting_that_is_also_repo_only_is_refused_naming_the_key_and_both_flags`,
  `a_per_user_setting_with_repo_only_false_is_fine`,
  `the_schema_accepts_a_per_user_setting_and_still_refuses_an_unknown_manifest_key`.
- `core/tests/settings_layers.rs` (the `ferry` fixture pack gains `account`, `perUser: true`):
  `a_per_user_pack_key_in_the_repos_file_is_refused_in_the_words_of_a_collide_key_and_not_applied`,
  `a_per_user_pack_key_in_a_repo_profile_is_refused_naming_it`,
  `a_per_user_pack_key_in_the_users_file_is_applied_and_says_user`,
  `a_per_user_pack_key_set_by_the_user_and_the_repo_keeps_the_users_and_refuses_the_repos`,
  `a_per_user_pack_key_that_nobody_set_has_no_value_and_says_default`,
  `a_pack_key_without_the_flag_is_still_the_repos_to_set`; `a_pack_key_is_found_with_its_pack_its_schema_and_its_flags`
  and the key-list test are extended.
- `host/tests/common/config_fixture.rs`: `Fixture::ferry_per_user` (a pack with `account` and `greeting`).
  `host/tests/config_get.rs`: `a_per_user_pack_key_in_the_users_file_is_applied_and_says_user`,
  `a_per_user_pack_key_in_the_users_board_file_is_applied_and_says_user`,
  `a_per_user_pack_key_in_the_repos_file_fails_naming_the_key`,
  `a_per_user_pack_key_in_the_repos_file_is_a_problem_in_place_and_the_users_value_stays`,
  `a_per_user_pack_key_in_a_repo_profile_fails_naming_the_key_and_the_profile`.
  `host/tests/config_set.rs`:
  `a_per_user_pack_key_is_written_only_to_the_users_files_and_read_back_as_the_users`.
  `host/tests/config_command.rs`: `a_per_user_pack_key_prints_its_value_and_the_users_layer`.

Seen red at runtime before the change (the new code stubbed back to `per_user: false` / no `perUser` handling):
- Core: the four `perUser` pack-check tests but the schema one (`perUser` was an unsupported keyword, a non-boolean
  and the `repoOnly` pair were not found), the invalid-fixture table test, `a_pack_key_is_found_...` (`per_user` was
  false), and the repo-file, repo-profile and user-plus-repo settings-layer tests (zero problems where one was
  expected).
- Host: `a_per_user_pack_key_in_the_repos_file_fails_naming_the_key` and `..._in_a_repo_profile_fails_...` (the
  daemon answered instead of refusing), and `..._is_a_problem_in_place_and_the_users_value_stays` (the repo's value won
  as `Repo`).
- Not red, kept as guards: the user-file, board-file, unset-key and no-flag tests, the `config set` write test and the
  `collide config get` line test. The user's layers never refused a per-user key, so they passed before. The schema
  test passes before too: `SchemaObject` is an open mapping, so the generated schema already accepted any flag; only
  its description changed, and the drift check covers that.

### Decisions for the owner

- **The refusal words.** A per-user pack key in the repo's file gets the text of `RepoFileRefusal`, the same as a
  Collide key: it names the key, lists what a repo may set, and says "a per-user key is one person's". The item asked
  for this; the text lists Collide's repo keys, which is a little odd for a pack key. Alternative: a shorter
  pack-key message. Recommendation: keep the one text (one place to change).
- **A pack's own profile.** `check_profile_key` refuses a per-user key only in a repo profile. A profile shipped by
  the pack (`ProfileSource::Pack`) may still set the pack's own per-user key. Alternative: refuse it there too, since
  a pack's profile is committed code. Recommendation: refuse it, in the item that declares the first per-user key
  (ts-0172-xc), with a test; it is a one-line arm. **Taken at review (coordinator):** refused here, since a pack's
  profile is the same for everyone who uses the pack. `check_profile_key` refuses it naming the key, the profile and
  the pack; `a_per_user_pack_key_in_a_profile_the_pack_ships_is_refused_naming_it` was seen failing without it.
- **`perUser` with `overridable`.** Allowed, as the item says only `repoOnly` excludes it. It has no effect: a repo
  value of a per-user key is never applied, so there is nothing to override. Alternative: refuse the pair at load
  (the registry already keeps its own per-user keys non-overridable). Recommendation: refuse it later if a pack author
  trips on it.
- **Where `config set` writes.** A pack key with a board goes to the board's own user file
  (`boards/<id>/config.yaml`), as every pack key does; the user's global `config.yaml` is read but not written. The
  item says `config set` of a pack key has no test yet; one existed
  (`a_pack_setting_is_written_under_config_and_the_pack`), the new test sits beside it.
- **Generated schema line length.** The one-line JSON descriptions in `schemas/PackManifest.*.json` pass 120 columns
  (the `SchemaObject` one already did, at 141). The TypeScript files stay within 120. Shortening the text would lose
  the flag list.
- **Plan text:** section 0.7 names `perUser` (added at review).

### Not done, by design

- No GitHub key is declared; `ts-0172-xc` declares `account` and `apiUrl` as per-user keys of `collide/github`.
- The Settings page shows a per-user pack key like any other; nothing there changes here.
- A user profile still needs `overridable` to set a pack key; unchanged.
