---
id: ts-0248-nz
kind: task
status: ready
title: "Allowed hosts from the pack and the board"
owners: []
links:
  - { type: blocked-by, to: ts-0247-vb }
---

## Goal

Stage 3e says the snapshot's network list "holds the pack's and the board's hosts", but no field declares them today:
`hosts.yaml` lists git-fetch hosts, and `BoardTrustReview.hosts` is for the trust screen. This item declares them and
resolves one list per run, which `ts-0249-zx` writes into the sandbox's network list and `ts-0256-jw` names in the
prompt. A host on the list is reached unasked; any other host raises `ts-0253-et`'s card.

Coordinator's decision (2026-12-02): an optional `hosts` list in the pack manifest (0.7, `pack.yaml`), and a
per-board `hosts` key in the person's layer. The repo's own board file may not set it, as it may not set the run mode
(`ts-0246-ft`): a repo that listed its own hosts could open the way out for a planted test.

## Success criteria

- **The pack's hosts.** The pack manifest takes an optional `hosts`: a list of host names, lowercase, no scheme, no
  port, no path, no wildcard. A malformed entry fails the pack's load with a problem that names the entry, as other
  manifest errors do. The schema and the generated types are regenerated (`pnpm gen`).
- **The trust screen** lists a pack's hosts with the words "Runs may reach these hosts without asking". The manifest
  is already in the pack's trust hash, so a changed list asks for trust again; a test shows it.
- **The board's hosts.** A per-board key in the settings registry (0.7, "Run guardrail keys"; the key's name is an
  item decision), of `ts-0247-vb`'s string-list type, set in the person's layer. Set in the repo's board file, it is
  refused with a problem naming the key, as the run mode is.
- **The run's list** is the union of the hosts of the pack whose role the phase runs and the board's hosts,
  lowercased, deduplicated and sorted. One function in `core` makes it, with no IO. A host that serves git
  (`ts-0253-et`'s list) is left off with a problem naming it, since such a host is only ever allowed once.
- The list is recorded on the run, so a later look at the run says which hosts it could reach.

## Tests

Write these first:

- Core: the union of a pack's and a board's hosts, lowercased, deduplicated and sorted; an empty list when neither
  has any; a git-serving host left off with its problem.
- Core: a manifest `hosts` entry with a scheme, a port, a path, a wildcard or upper case fails the load, naming it.
- Host: the board key in the repo's board file is refused, naming the key; in the person's layer it is read.
- Host: the run's record holds the resolved list.
- App unit: the trust screen lists a pack's hosts with their words, and shows nothing for a pack with none.

## Notes

- IMPLEMENTATION_PLAN.md: Stage 3e, "The snapshot's sandbox settings" (the network list) and "A host the run wants";
  0.7, the pack manifest and "Run guardrail keys"; 0.11 for the trust screen.
- Built after `ts-0247-vb`, which adds the string-list type, and before `ts-0249-zx`, which writes the list.
- The stage names no criterion for where hosts come from (a gap in the stage's text); the criteria here are the
  split's (2026-12-02).
- No new dependency. Area: `core` (the manifest type, the settings registry, the resolve function), `host` (the board
  key's layer check, the run record), `app/src/` (the trust screen), schemas and generated types.
