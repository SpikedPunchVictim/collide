---
id: ts-0554-tl
kind: task
status: done
title: "Send a run's task title with the run"
owners: []
links:
  - { type: raised-by, to: ts-0540-ov }
---

## Goal

Show the titles on the Overview at once. Each was a `task.get` of its own, which loads the board's line: 1.5 to 2 s a run
on the real board, about 25 s for 27 runs, and again on every visit (measured 2026-12-23).

## Success criteria

- `run.list` and `run.get` give each task's title from the board's corpus, and never wait for one that is not loaded.
- The Overview reads a task only for a run that came without a title.

## Tests

- A run's title is the task's; the Overview asks for no task when the runs have titles.

### Built (2026-12-23)

`RunTaskRef.title`, filled in `summary_of` from a corpus that is already loaded. Both tests are in: `daemon_corpus` and
`runs-ui`. `useTitles` stays for a run whose board is not loaded yet.
