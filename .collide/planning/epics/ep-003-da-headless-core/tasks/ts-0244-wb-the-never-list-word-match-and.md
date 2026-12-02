---
id: ts-0244-wb
kind: task
status: ready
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
