---
id: ts-0264-aa
kind: task
status: ready
title: "A run's collide reaches the daemon from inside its sandbox"
owners: []
links:
  - { type: blocked-by, to: ts-0263-rd }
---

## Goal

A run's agent cannot reach the daemon with `collide` in either guard mode, so the follow-ups the builder's prompt
tells it to file with `collide task create` are lost. Found by `ts-0259-tq`'s first real run (R4a, contained,
2026-12-04), and again by a probe run in which the agent tried to file what it found:

`collide: the daemon is not running and did not start: could not open the lock file <root>/run/lock: Operation not
permitted (os error 1)`

There are two causes. The CLI's start (`ensure_daemon`) takes the lock file's `flock` before it probes the socket, and
the run's sandbox gives back only the socket in the daemon's `run/` folder. Behind that, the CLI signs in with the
owner's token file, which `ts-0249-zx` denies to the run on purpose. Plan 0.2 already says that from Stage 3e a run
gets a token of its own in its run folder, made as the ask's is; Stage 3e's split left that out. The owner chose the
per-run token (2026-12-04).

## Success criteria

- The CLI probes the socket before it takes the lock: when a daemon answers, it is used and the lock file is not
  touched. Only a start for a daemon that does not answer takes the lock, as today.
- Inside a run (`COLLIDE_RUN` set), the CLI never starts a daemon. When the socket does not answer, it fails and says
  so in plain words: the daemon is not answering, and a run's `collide` does not start it.
- The daemon makes a token for each run when its phase starts (`mint_token`, as for the ask) and writes it in the
  run's folder as `token`, mode `0600`. The run's sandbox already reads that folder. The daemon removes the file and
  forgets the token when the run ends, by any end: done, failed, stopped, the sweep, or a restarted daemon that finds
  the run over. A restarted daemon that adopts a live run reads that run's token back, so the run's `collide` keeps
  working.
- With `COLLIDE_RUN` set, the CLI reads `<data>/runs/<COLLIDE_RUN>/token` and sends it in `initialize`, and does not
  read the owner's token file. Without `COLLIDE_RUN` it is as today.
- A connection that signs in with a run's token is that run's agent, whatever its process tree says: the least power,
  and only the run the token belongs to. A token of a run that has ended is refused as a wrong token is. The owner's
  token works as today, and for it who is asking still comes from the process tree.
- The run's token is never in an environment variable, the run's record, its events, the daemon's log or the Queue.
- The owner's token file stays on the run's deny lists (`ts-0249-zx` unchanged).
- Plan 0.2 ("The CLI's token" and the paragraph on the socket's per-client token) says what was built.

## Tests

Write these first:

- the start: a daemon that answers is used when the lock file cannot be opened (its folder mode `0500`), with no
  lock taken (red today);
- the start with `COLLIDE_RUN` set and no daemon: refused with the sentence above; no lock file made, nothing
  started;
- `initialize` with a live run's token: the actor is that run's agent, from a peer whose tree has no marker; a
  person-only operation is refused; an ended run's token is refused;
- the run's `token` file: present with mode `0600` while the phase runs; gone after the run ends done, and after a
  stop;
- end to end (as `host/tests/task_daemon_process.rs` does): `collide task create` with a live run's `COLLIDE_RUN`,
  the owner's token file unreadable and the lock file unopenable, creates the item in the private root as the
  run's agent;
- `host/tests/token_not_in_env.rs` covers the run's token.

## Notes

- The start: `ensure_daemon` and `ensure_running_from_cli_kind` in `host/src/launch.rs`; the commands that call it
  (`task_daemon.rs` `start_daemon`, and `board_cli.rs`, `config_cli.rs`, `config_set_cli.rs`, `pack_cli.rs`,
  `run_cli.rs`, `stop_cli.rs`).
- The sign-in: `OwnerClient::connect_as` in `host/src/owner_client.rs`; `mint_token`, `classify_peer` and `Caller`
  in `host/src/auth.rs`; `check_initialize` in `core/src/owner.rs`. The ask's token: `host/src/ask_runner.rs`
  (made at launch, removed at the end). `RunToken` in `host/src/otlp.rs` may be reused.
- The run's folder is `SandboxPlan.run_dir`, already in `allowRead`.
- `ts-0259-tq` checks it for real: a contained run's agent runs `collide task create`.
