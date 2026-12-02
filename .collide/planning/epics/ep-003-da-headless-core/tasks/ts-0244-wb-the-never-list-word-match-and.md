---
id: ts-0244-wb
kind: task
status: done
title: "The never-list word match and its corpus"
owners: []
links:
  - { type: blocked-by, to: ts-0242-dl }
---

## Goal

The never-list's word match, as a pure function in `collide-core`: a command string in, a verdict out. No IO, no
clock, no daemon. `ts-0245-bz` wraps it in the hook's program. The match and its corpus come first so that what is
denied and allowed is fixed by tests before any wiring.

It implements Stage 3e's "Collide's never-list hook" and open question 19's list (answered). It denies with the
refusal message of 0.3, for example "`git push` is not allowed in Collide runs. Commit locally; Collide merges your
branch when the person accepts it."

**The list** (open question 19): `git push`, `git send-pack`, `git lfs push`, `gh` write verbs, `npm`, `pnpm`, `yarn`,
`cargo` and `uv` publish, `docker push`, `git credential`, `git update-ref`, `git branch -f` and `-D`,
`git filter-branch`, `git maintenance`, and `kubectl` commands that change a cluster. `git -c` is not on it (dropped).
The exact `gh` verbs and `kubectl` verbs are an item decision; the builder lists them in a table of the module
with a line of reason each, and says which source it used.

**The match.** It splits the command into words, and the text of each quoted string into words again. It denies when
a listed program's subcommand, after its global options (`-C <dir>`, `--git-dir`, `-c k=v`), is an entry's. A word
elsewhere does not count: `git commit -m "fix push"` is allowed (design review, 2026-12-02). It is a word match,
not a parser. The sandbox is the wall behind it.

## Success criteria

- The module lives in `core/src/` beside the other pure rules (name an item decision), has no IO and no dependency
  beyond what `core` already has, and exposes one function and a refusal type that carries the entry that matched
  and the message.
- Denied, each entry of the list in these forms: plain; after `-C <dir>`, `--git-dir=<dir>` and `-c k=v`; behind
  `env`, `command`, `nohup`, `time` or `timeout`; in a subshell and in a compound (`&&`, `||`, `;`, `|`, a newline);
  with quoted words; inside `bash -c "…"` and `sh -c '…'`; and in the wrapper form a user-level hook that rewrites
  commands produces (the builder reads how S15 R3's rewriting hook shaped a command from `paid.md` and writes that
  shape as fixtures).
- Allowed: the dogfood's 33 approved commands (the builder gets them from `ts-0223-mx`'s record and the S15 E1 replay
  text; if the commands themselves are not in tracked text, the corpus holds stand-in commands of the same shapes and
  the item says so) and `git commit -m "fix push"`.
- Misses, recorded as such in the corpus with the reason "the sandbox covers it": `sh push.sh`, `npm run ship`, an
  alias (S15 R4b measured the first).
- A quoted mention (`grep 'git push' notes.md`) is denied, and the corpus records it as a known over-block.
- Not a crash on any input: an empty string, an unterminated quote, a very long line, control characters. The
  function returns a verdict for each. A command the splitter cannot parse (an unterminated quote) is matched
  again on its words split at blanks and shell punctuation, quotes ignored, and denied only when that finds an
  entry. There is no blanket deny: an apostrophe in a heredoc must not refuse a commit. The corpus holds
  `git commit -F - <<'EOF'` with a body line holding `don't`, allowed, and the same with `git push` on a later
  line, denied (coordinator's decision, 2026-12-02).
- The corpus is a file of cases, one per line, each with its expected verdict and a reason, read by one table test.
  A corpus case that is not one of denied, allowed or recorded-miss fails the test.

## Tests

Write these first, in `core/tests/`:

- The corpus table test over the cases above, one assertion per case, with the case's line in the failure message.
- Global options: each of `-C`, `--git-dir`, `-c k=v` before the subcommand, singly and together.
- Wrappers: each of `env`, `command`, `nohup`, `time`, `timeout 5`, stacked two deep.
- Quoting: `bash -c "git push"`, nested `sh -c 'bash -c "git push"'`, a quoted word that is not a program.
- Compounds and subshells: `cd x && git push`, `(git push)`, `a | git push`, a newline between commands.
- Allowed: `git commit -m "fix push"`, `git log --grep push`, `cargo test`, `npm run ship` (a recorded miss),
  `echo git`.
- Robustness: the inputs of the last criterion, each returning without a panic.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "Collide's never-list hook" and Success Criteria (the hook's word match, over a
  corpus); 0.3, How a Claude run is guarded (the refusal message); open question 19.
- S15 R4b: the hook caught `git push` and `git -C . push` and missed `sh push.sh`. S15 E1: 0 never-list hits in 80
  Bash calls; 59 of 70 asks began with `cd`.
- The match must not read the repository, the environment or the network. A test that sets an environment variable
  and expects the same verdict is the proof.
- Area: `core` only. Items of Stage 3e run one at a time, in order, because they share `core`, `host` and `app/`.

### Built

- **The module** `core/src/never_list.rs` (`pub mod never_list` in `core/src/lib.rs`), beside the other pure rules.
  No IO and no new dependency. It exposes `check(&str) -> Result<(), Refusal>`, `Refusal { entry: &'static Entry,
  message }`, `Entry { program, words, flags, reason }` and the table `NEVER_LIST`. The message is the one of 0.3,
  built from the words that matched (`git -C . push` reads as `git push`).
  - The match, in `split` and `match_words`: words split at blanks; `;`, `&`, `|`, `(`, `)`, a backtick and a newline
    end a command; a quoted or escaped word whose text holds a blank or punctuation is split again as a command of
    its own (that is how `bash -c "…"` and nested `sh -c 'bash -c "…"'` are seen). A listed program may stand
    anywhere in a command, so `env`, `command`, `nohup`, `time`, `timeout 5` and `wrap` need no case of their own.
    `skip_options` steps over the program's global options (`-C <dir>`, `--git-dir[=]`, `-c k=v`, and the value
    options of `value_options`) before each word of an entry.
  - A command `split` cannot parse (an unterminated quote) goes to `scan_flat`: words at blanks and punctuation,
    quotes ignored, denied only when that finds an entry. No blanket deny.
  - The table has a reason on each line. The `gh` verbs are from `gh`'s command manual and the `kubectl` verbs from
    its command reference, as I knew them; no network was used (see Decisions).
- **The corpus** `core/tests/fixtures/never_list_corpus.jsonl`: 883 cases, one JSON object per logical line
  (`verdict`, `reason`, optional `entry`, `command`). A physical line that ends in a backslash continues on the next,
  so every line is within 120 columns; the header says so. It was made by a script that is not in the repository.
  It holds each entry of the table in its plain form; the 18 named entries (the list of open question 19, with `gh pr
  create` and `kubectl apply` for the two big groups) in about 45 forms each (the git ones also after each global
  option); the allowed commands; the misses (`sh push.sh`, `npm run ship`, `git p` and others, reason "the sandbox
  covers it"); the over-blocks (`grep 'git push' notes.md` and others, reason "known over-block"); the heredoc
  cases; and the dogfood's 33 commands.
  - **The 33 are stand-ins of the same shapes**, as the item allows: the real workspace path is
    `/home/dev/App Support/Collide/workspaces/run-N` and the person's rewriting wrapper is `wrap` (17 of the 33). The
    commands themselves are not in tracked text. Line form: one JSON object per logical line, the command a JSON
    string, so heredocs are `\n` inside it.
  - The wrapper form comes from S15 R3 in `paid.md` (`<wrapper> git push`, matched after the hook's rewrite); the
    fixtures write `wrap git push`, `wrap git -C . push`, `cd x && wrap git push` and the like.
- **Tests** `core/tests/never_list.rs` (37): the corpus table test `every_corpus_case_gets_its_verdict` (one assertion
  per case, the corpus line in the message, and the entry when the case names one);
  `the_corpus_denies_every_entry_in_its_plain_form`;
  `the_corpus_holds_the_dogfoods_33_commands_as_allowed`; `the_corpus_records_the_misses_and_the_over_blocks`;
  `a_case_that_is_not_denied_allowed_or_a_miss_fails_the_read`; the continuation rule; the refusal message and entry;
  global options (`git_global_options_before_the_subcommand_do_not_hide_it`, the other programs', and a value that
  looks like a subcommand); wrappers (`each_wrapper_leaves_the_entry_denied`, stacked two deep, the wrapper form of a
  user-level hook, a path or variable before the program); quoting (`bash -c`, nested `sh -c`, a quoted program or
  subcommand, a quoted word that is not a program, the over-block); compounds, subshells and the same words in two
  commands; allowed commands; `git branch` flags; `every_entry_is_denied_in_each_wrapper_compound_and_quoting_form`
  and `every_git_entry_is_denied_after_each_global_option` (every table entry, built from the table); the heredoc
  pair; robustness (`unterminated_quotes_get_a_verdict_from_the_words`, `odd_inputs_return_a_verdict_and_do_not_panic`,
  `a_very_long_line_returns_a_verdict`, `quoting_nested_deep_is_denied_at_every_level`, a scrambled-text run with a
  fixed generator); and `the_verdict_does_not_depend_on_the_environment`.
  - **Red at runtime.** With `check` stubbed to always allow (the stub is gone), 23 of 37 failed on their asserts
    (every test that denies something, the corpus test among them, at its first denied case) and 14 passed: the
    allow-only tests, the corpus-shape and table tests, and the robustness tests that only need a verdict. Those 14
    cannot fail against an allow-all stub; the corpus's allowed and miss cases are tested by the corpus test only
    from the other side, by the real run (35 of 37 passed on the first real run, and the two failures were the
    `yarn npm publish` entry, below).
  - `the_verdict_does_not_depend_on_the_environment` sets `GIT_DIR`, `PATH`, `HOME` and `GIT_PUSH` in the process
    (edition 2024 makes `set_var` `unsafe`). It is safe under nextest, which runs each test in its own process; under
    `cargo test` another thread of that binary could read the environment at the same time.
- **A decision the first real run forced.** `yarn npm publish` matched `npm publish` first, because `npm` is a listed
  program word, so a separate `yarn npm publish` entry could never be the one named. The entry is not in the table;
  the form is a corpus case denied under `npm publish`.

### Decisions for the owner

- **Module name and place: `core/src/never_list.rs`.** Alternative: a `guard` module that later holds the ask
  rules. Recommendation: keep this name; split it only if a second rule joins it.
- **The program may stand anywhere in a command.** Alternative: only in command position behind a fixed wrapper list
  (`env`, `command`, `nohup`, `time`, `timeout N`). That misses `wrap git push` and any other wrapper, which S15 R3
  measured. Cost of mine: `echo git push` and any quoted `git push` are denied (the item records the quoted one as
  an over-block). Recommendation: keep it; the sandbox still stands behind both.
- **The `gh` entries are a verb list for every noun** (`gh * create`, 39 verbs), plus `gh api` whole, and `gh auth`
  `login`, `logout`, `refresh`, `setup-git` and `token`. Source: `gh`'s manual, from memory. Alternatives: a table of
  noun and verb pairs (exact, about 100 lines); or `gh api` allowed with a method check. Over-blocks: `gh label clone`
  is not listed (it writes but its verb `clone` also names `gh repo clone`, a read), `gh api` reads are denied, and
  `gh config set` is denied though it is local. Recommendation: keep the verb list; revisit when `gh` is in a real
  run.
- **The `kubectl` entries** are the 21 verbs that change a cluster or run code in a pod (`apply`, `create`, `delete`,
  `replace`, `patch`, `edit`, `scale`, `autoscale`, `expose`, `run`, `set`, `label`, `annotate`, `taint`, `cordon`,
  `uncordon`, `drain`, `exec`, `attach`, `cp`, `debug`), `rollout` `undo`, `restart`, `pause`, `resume`,
  `certificate` `approve` and `deny`, and `auth reconcile`. `exec`, `attach`, `cp` and `debug` are my addition: they
  do not change an object, but they reach a pod. Left out: `config`, `port-forward` and `proxy` (local, or the
  sandbox's). Recommendation: keep.
- **Publish entries stay to the owner's list**: `publish` for `npm`, `pnpm`, `yarn`, `cargo` and `uv`; `docker push`
  and `docker image push` (the second is my addition). Not on it: `npm unpublish`, `npm deprecate`, `npm dist-tag`,
  `cargo yank`, `docker manifest push`, `docker buildx build --push`. Recommendation: add `npm unpublish` and
  `cargo yank` if the owner wants publishing treated whole; the registry host is not reachable without an allow.
- **`git branch`: `-f`, `--force` and a short cluster holding `f` or `D` (`-fd`)**, anywhere after `branch` up to
  the next listed program. Not matched: `-M` and `-C` (force rename and copy). Recommendation: add `-M` if a
  force rename of the main checkout's branch matters.
- **One refusal tail for every entry** ("Commit locally; Collide merges your branch when the person accepts it.").
  It reads oddly for `kubectl apply`. Alternative: a tail per group. Recommendation: one tail now; a per-group tail
  when the hook's message is shown to a person (`ts-0245-bz`).
- **The wrapper unknown to the match stays visible only by its words.** A program that runs a listed program under
  another name (`wrap` stands in for the person's own) is matched because the listed word follows it. A wrapper
  that changes the word's form (a path with a variable, `$(echo git) push`) is a miss for the sandbox.
- **Plan text**: none to propose. Success Criteria of Stage 3e say "denies each never-list entry … in the wrapper
  form"; the corpus does it for every table entry in the plain form and for the 18 named ones in all forms, and the
  Rust tests cross every entry with the wrapper, compound and quoting forms.

### Not done, by design

- The hook's program, its `PreToolUse` wiring, the snapshot's settings and the refusal's reaching Claude:
  `ts-0245-bz`.
- The decision record (`GuardDecision`) for a refusal, and the run's rules in the prompt: later items of Stage 3e.
- The never-list rendered into another agent's own config: Stage 3g.
- `sh push.sh`, `npm run ship`, `git p` and `$VAR push` are misses by design; the sandbox covers them (S15 R4b).
- No wire type, so no `pnpm gen`.

Coordinator's fix before the commit: bash's `$'…'` and `$"…"` quoting kept the `$` in the word, so `$'git' push`
(which runs `git push`) was allowed. `split` now drops a `$` that comes right before a quote. Two corpus cases
(`$'git' push`, `$"git" push`, both denied) were red at runtime without the fix and green with it. Escapes inside
`$'…'` (`\x67it`) are not decoded; the sandbox covers those. The builder's recommendations are taken as they stand.
