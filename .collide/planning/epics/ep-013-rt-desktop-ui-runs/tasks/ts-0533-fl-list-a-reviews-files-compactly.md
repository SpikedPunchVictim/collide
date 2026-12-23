---
id: ts-0533-fl
kind: task
status: done
title: "List a review's changed files compactly"
owners: []
links: []
---

## Goal

Each changed file of a run under review had a panel of its own, so a run that changed many files filled the Queue page
(owner, 2026-12-23).

## Success criteria

- The changed files are one list of compact rows that scrolls by itself, with the same words in each row and the counts at
  the right.
- The keyboard reaches every row, and the picked file is marked.

## Tests

- A run with 200 changed files in a real browser: the list's height, a row's height, the counts' place, the keyboard.

### Built

- `app/src/loop/Queue.tsx`: rows in one bordered list, at most 40% of the window high.

### Remaining

- Nothing.
