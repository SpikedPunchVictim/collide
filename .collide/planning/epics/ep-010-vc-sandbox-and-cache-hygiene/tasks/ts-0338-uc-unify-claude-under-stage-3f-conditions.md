---
id: ts-0338-uc
kind: task
status: ready
title: "Containment: settle the three conditions for running Claude under Stage 3f's sandbox"
owners: []
links:
  - { type: blocked-by, to: ts-0333-np }
---
## Goal

S16 (`sp-0013-cu`) showed that Claude runs under Stage 3f's profile and proxy, and that they hold its Read, Write,
Edit, WebFetch and MCP servers as well as Bash. The owner kept Stages 3e and 3f separate (2026-12-22) until three
conditions are settled. This item settles them, so the owner can decide again. It does not switch any run over.

## Success criteria

- **Keychain:** `com.apple.SecurityServer`, which sign-in needs, opens the keychain to the whole run. Either the owner
  accepts that, or the login reaches Claude another way, measured. Whether Bash can read Claude's own login item is
  measured with a decoy item.
- **Transcripts and resume:** a contained run keeps its login, writes its transcript and resumes from it, without write
  access to all of `~/.claude`.
- **The real launch line:** a run started as Collide starts one (guard hook, stdio permission protocol, daemon, no
  `--dangerously-skip-permissions`) passes S16's probes, plus `open`, `osascript`, `launchctl` and a preference write.
- The result is a recommendation to the owner: unify, or keep both with the reason.

## Tests

- Opt-in real runs on the S16 harness (`host/tests/adapters/claude/spike_3f.rs`), ledgered, with a cap the owner sets.
- Every denial check demands the specific error.

## Notes

- Keychain commands and the temporary login are the owner's, as in `ts-0243-zv`.
- Also open from S16: Bash can reach `api.anthropic.com` through the run's shared proxy (inferred).
