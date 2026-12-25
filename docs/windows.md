# Developing Collide on Windows

The CLI, the daemon and the desktop app build and run on Windows. macOS is still the platform Collide ships for first:
"What Windows does not have" below lists the differences.

## Set up

The versions are the ones `.github/workflows/ci.yml` and `package.json` name. Change them there and here together.

1. **Visual Studio Build Tools** with "Desktop development with C++" (the MSVC compiler and a Windows SDK).
2. **Node 24.18.0.** With [fnm](https://github.com/Schniz/fnm) another Node on the machine can stay as it is:

   ```powershell
   fnm install 24.18.0
   fnm env --shell powershell | Out-String | Invoke-Expression
   fnm use 24.18.0
   ```

   The last two lines are for one shell; run them in each new one, or put them in your PowerShell profile.
3. **pnpm**, any recent version: it switches to the version `packageManager` names.
4. **Rust 1.98.0**, for this folder only, and the test runner:

   ```powershell
   rustup toolchain install 1.98.0 --component clippy --component rustfmt
   rustup override set 1.98.0
   cargo install --locked cargo-nextest@0.9.152
   ```

5. **Developer Mode** (Settings, search for "Developer Mode"). Without it Windows refuses to make symbolic links, and
   the tests that make one fail with `EPERM ... symlink`.
6. In the repository: `pnpm install --frozen-lockfile`, then `pnpm build:packs`.

`.gitattributes` keeps every text file on LF. A checkout made before it existed has CRLF files: clone again, or, with
nothing uncommitted, run `git rm -r --cached -q .` and then `git reset --hard`.

## Daily commands

```powershell
cargo build -p collide-host -p collide-app --bins --jobs 3
.\target\debug\collide.exe tasks
.\target\debug\collide-app.exe
```

`collide.exe` and the app start the daemon when none runs. The app shows the page in `app/dist`, so run
`pnpm --filter @collide/app build` first and after each change to the page.

```powershell
pnpm typecheck
pnpm --filter @collide/app test:unit
cargo nextest run --workspace --build-jobs 3
cargo clippy --workspace --all-targets -- -D warnings
pnpm check
```

Two things that differ from macOS:

- **A running program cannot be replaced.** A build fails with "failed to remove file ... Access is denied" while the
  daemon it would replace runs. Stop the daemon first. To work beside a daemon you use, set `COLLIDE_DAEMON_ROOT` to
  another folder and build with another `CARGO_TARGET_DIR`.
- **Memory.** With 16 GB, many jobs fail with "The paging file is too small" (os error 1455), `rustc-LLVM ERROR: out of
  memory` or `found invalid metadata files`. Lower `--jobs` (`--build-jobs` for nextest), and set `CARGO_PROFILE_DEV_DEBUG=0` when you do not
  need a debugger.

## Runs of Claude, through WSL 2

Claude Code's sandbox exists on macOS, Linux and WSL 2, not on Windows itself, and Collide starts no run without it. So
the daemon, the repositories and the agents live in a Linux distribution of WSL 2, and the app of Windows talks to that
daemon. A person who only looks at boards does not need any of this.

### Set up the distribution

Any distribution of WSL 2 will do; this was built and tested on Ubuntu 24.04. A separate one keeps agents away from your
other work:

```powershell
wsl --install Ubuntu-24.04 --name collide
```

In it, turn off the drives and the programs of Windows, so nothing there can reach them, whatever the sandbox does. Put
this in `/etc/wsl.conf`, then run `wsl --terminate collide` from Windows:

```ini
[boot]
systemd=true
[automount]
enabled=false
[interop]
enabled=false
appendWindowsPath=false
```

Then, inside it:

1. `sudo apt install bubblewrap socat git build-essential pkg-config lsof python3`
2. Node, pnpm, Rust and `cargo-nextest`, in the versions of "Set up" above.
3. Claude Code, then run `claude auth login` in the distribution. A sign-in on Windows does not count there.
4. Clone Collide in the distribution's own file system, and run `pnpm install --frozen-lockfile`, `pnpm build:packs` and
   `cargo build -p collide-host --bins`.

### Use it

```powershell
.\target\debug\collide.exe wsl use collide --link /home/<you>/collide/target/debug/collide-app-link
.\target\debug\collide.exe wsl status
.\target\debug\collide.exe wsl off
```

`use` checks the distribution, connects once and says what a run would still miss. `--link` is not needed when
`collide-app-link` is on the `PATH` of a login shell there. Restart the app after a change.

- **Repositories must be in the distribution.** The folder picker opens in `\\wsl.localhost\<distro>\home` and refuses a
  folder of Windows.
- **The choice is the app's only.** `collide.exe` in a Windows terminal still uses the daemon of Windows, with its own
  boards. For the same boards as the app, run `collide` in the distribution.
- **The distribution stays up while its daemon runs**, also after the app is closed, so that runs go on. To stop it all:
  `wsl --terminate collide`.
- Build both sides from the same commit: the app and the daemon speak one protocol version.

### How it works

- `host/src/wsl.rs` (Windows) starts `collide-app-link` (`host/src/app_link.rs`, Linux) with `wsl.exe` for each
  connection. Its first line has the daemon's token, and after that its input and output are the daemon's socket.
- `host/src/run_mailbox.rs` (Linux): Claude's sandbox there refuses every Unix socket, so a run's own `collide` reaches
  the daemon through named pipes in the run's temp folder. The daemon takes such a call as that run's agent, whatever
  token it brings.
- `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` is off for runs on Linux. With it on, Claude Code 2.1.358 let sandboxed commands
  write outside the worktree. The sandbox is told the names of the sign-in variables to remove instead
  (`sandbox_settings::DENIED_ENV`).

Claude's sandbox puts its sockets in the run's temp folder, and Linux limits a socket's path to 107 bytes. So the data
folder on Linux is a short one, `~/.local/share/collide`. With a Linux user name over 13 letters a run is refused with
the reason; set `COLLIDE_DAEMON_ROOT` to a shorter folder for the daemon.

### What Linux does not have yet

- **A store for secrets.** A pack that needs one says that it is unavailable.
- **The sandbox around other agents than Claude**, which is macOS's only.
- **The app's own UI tools for agents**: they listen on Windows, where an agent in WSL does not reach them.

## Known test failures

Measured on 2026-12-24 with Developer Mode off: 23 of the host's tests fail, 9 of `packs/plan`, 2 of
`fixtures/arch-plan-tests`, and 1 each of `app` and `packages/pack-sdk`. Each makes a symbolic link and checks how
Collide treats it. Windows gives a program that may not
make one a junction or a hard link instead, and git stores neither as a link. They have not been run with Developer
Mode on. Any other failure is a real one.

Hundreds of failures that name `node` or a built-in pack mean that the shell has another Node: check `node --version`.
`listing_sixteen_hundred_tasks_...` and `events_appended_while_the_replay_...` have time limits and can fail on a busy
machine; run them alone. In a distribution of WSL every test of the host passes with `/tmp` in memory (`tmpfs`, over
5 GiB, which is the least free space a run starts with); on its disk those two and a few others can be too slow.

Tests that cannot mean anything on Windows (executable bits, `chmod 000`, `launchd`, `lsof`, signals to oneself) are
skipped there, each with its reason: look for `cfg_attr(windows, ignore = ` and `skipIf(process.platform === 'win32'`.

## How the port is made

Everything that differs between systems is in `host/src/os/`: `unix.rs` and `windows/` offer the same names, and the rest
of the crate calls `crate::os` and holds no Windows code. Write new code the same way, and check the other systems
before you push: `cargo check --target aarch64-apple-darwin -p collide-host` needs only `rustup target add` and a C
compiler for SQLite.

| On Unix | On Windows |
|---|---|
| process groups and signals | Job Objects; a "signal" ends the process with a code that names it |
| a PTY | ConPTY |
| `AF_UNIX` sockets, and the peer's uid and pid | the same sockets, and the owner of the peer's process |
| file modes | access lists: private means this user, the system and the administrators; anything else is the folder's |
| the login shell's environment | the user's and the machine's variables, as Windows has them now |
| the keychain | the Credential Manager |
| `caffeinate` | a power request |
| `lsof` | the system's table of TCP sockets |
| `~/Library/Application Support/Collide` (Linux: `~/.local/share/collide`) | `%LOCALAPPDATA%\Collide` |

Tests that run a script (`#!/bin/sh`) use the `sh` of Git for Windows: `host/tests/common/script_runner.rs` is a small
launcher that a test puts beside the script. The TypeScript tests use the same launcher through
`scripts/script-launcher.ts`. `host/tests/windows_platform.rs` tests the platform layer with no scripts.

## What Windows does not have

- **The sandbox, and so runs of Claude Code on Windows itself.** There is no counterpart of macOS's Seatbelt, and Claude
  Code has its own sandbox on macOS, Linux and WSL 2 only. Both guard modes ask for it with `failIfUnavailable`, so a
  run never falls back to no sandbox by itself. Runs go through WSL 2, above.
- **launchd.** The daemon is started detached, and is not started again when it ends until something needs it.
- **Notifications** of the system.
- **`claude.cmd`.** Windows cannot pass every argument safely to a `.cmd` file. Use the native `claude.exe`, not the one
  npm installs.
- **Copy-on-write clones** (`ts-0335-wx`): the toolchain cache folders of a new workspace start empty.
- **Executable bits.** A file has none, so the id of a `dev:` pack folder that holds an executable file differs from the
  one macOS and Linux give. Packs that come from a repository are not affected.
- **Speed of the store.** Each event opens and closes the database, about 17 ms on Windows. The first listing of a board
  with 1,600 new tasks took 27 seconds here.
- **The browser tests, `pnpm look` and `pnpm drive`:** their scripts use `/bin/sh`, `/bin/ps` and `/tmp`.
