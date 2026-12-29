---
id: ts-0500-kn
kind: task
status: ready
title: "Measure Gemini's agent tool as a builder"
owners: []
links: []
---

## Goal

Know what a Gemini agent needs to write code under Collide, before its adapter is built (owner, 2026-12-23: Gemini is
first among the other vendors).

## Success criteria

- A spike record answers, for the Antigravity CLI (`agy`, which the owner has installed) and for Gemini CLI: how it is
  started without a terminal, how it asks for permission and what the request says, how a session is resumed, what it
  reports of tokens and cost, how it signs in, and which models it offers.
- It says which of the two Collide should drive, and why.
- It runs, or does not, inside Stage 3f's sandbox and proxy, with the hosts and folders it needs. Its own sandbox stays
  off: a run uses one, never two.
- The never-list holds in its own config, tried with real commands, or the record says what gets past.
- The spend is under a cap the owner gives first. (**Owner cap: $50**, 2026-12-29.)

## Tests

- The harness is opt-in and ignored in a normal test run, as `spike_3f.rs` is.

## Notes

- IMPLEMENTATION_PLAN.md: Deferred, "Other agent tools"; Stages 3f and 3g. S14 design read Gemini CLI's documentation
  only. The read-only reviewer (`ts-0330-hq`) already starts `gemini`, which the owner does not have installed.
