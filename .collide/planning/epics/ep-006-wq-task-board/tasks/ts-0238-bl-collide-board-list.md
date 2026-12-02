---
id: ts-0238-bl
kind: task
status: ready
title: "collide board list"
owners: []
links: []
---

## Goal

`collide board` has one subcommand, `remove` (`ts-0222-gx`; `host/src/board_cli.rs`, dispatched in
`host/src/bin/collide.rs`). To find a board's name for it, a person must provoke its "no board is named" error,
which lists the boards. `collide board list` prints them. Run 3 of the owner's dogfood (`ts-0223-mx`).

## Success criteria

- `collide board list` calls the daemon's `board.list` (as `remove_with` does) and prints one line per board: its id,
  two spaces, its folder (`root`). A board whose folder is missing (`missing`, `missing_reason` on `BoardSummary` in
  `core/src/owner/board.rs`) ends its line with "  (missing: " and the reason in words: "the folder is gone", "not
  a checkout", "another repository". With no board it prints "Collide has no board." Exit code `exit::OK`.
- It takes no arguments: any argument is a usage error (`exit::USAGE`) that prints `USAGE`, as `remove` does.
- `list_with(paths, args, out, err)` beside `remove_with`, and `run_list` beside `run_remove`, so tests can pass a
  daemon's paths. `USAGE` gains `usage: collide board list`. The `board` summary in `host/src/commands.rs` names both
  subcommands. The "no board is named" error of `remove` is unchanged.

## Tests

- In `host/tests/board_cli.rs`, beside the `collide board remove` tests and with their fixture: two boards list as
  two lines with id and folder; a board whose folder was deleted shows "(missing: the folder is gone)"; no board
  prints "Collide has no board."; `list extra` exits with the usage code.
- Run only these, from the repository root:

```sh
cargo nextest run -p collide-host --test board_cli
cargo clippy -p collide-host --all-targets -- -D warnings
cargo fmt --all
```

## Notes

- Never run the built `collide` against your own daemon: the tests start their own, under a temporary folder.
- No new dependency.
