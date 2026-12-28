//! `collide disk` (ts-0560-cc): what the board of this folder uses on disk, and clearing it, through the daemon's
//! `workspace.disk` and `workspace.clear`.
//!
//! - `disk`: the board's toolchain cache and the folders of its runs that are over, each with its size, and why one
//!   cannot be cleared.
//! - `disk clear cache|<run> [--yes]`: says what goes and asks `Clear it? [y/N]`. With no terminal and no `--yes` it
//!   refuses.
//!
//! Exit codes: [`exit::OK`] (also for a no at the question), [`exit::USAGE`], [`exit::ID`] for a run the board does
//! not have, [`exit::FAILED`], and [`exit::REFUSED`] for a clear that is refused or that no person confirmed.

use crate::config_cli::open_board_summary;
use crate::daemon::{DaemonPaths, ROOT_ENV};
use crate::launch::ensure_running_from_cli;
use crate::owner_client::{ClientError, OwnerClient};
use crate::pack_cli::ask;
use crate::task_cli::exit;
use collide_core::owner::{
    WorkspaceClearParams, WorkspaceClearResult, WorkspaceDiskParams, WorkspaceDiskResult, code,
};
use std::io::{IsTerminal, Read, Write};
use std::path::Path;
use std::time::Duration;

pub const USAGE: &str = "\
usage: collide disk
usage: collide disk clear cache|<run> [--yes]";

/// Sizing or deleting tens of gigabytes of small files takes minutes.
const WAIT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskArgs {
    List,
    /// `run` is `None` for the toolchain cache.
    Clear {
        run: Option<String>,
        yes: bool,
    },
}

/// Reads the arguments after `disk`. The error is the message to print with the usage.
pub fn parse(args: &[String]) -> Result<DiskArgs, String> {
    let Some((first, rest)) = args.split_first() else {
        return Ok(DiskArgs::List);
    };
    if first != "clear" {
        return Err(format!("unknown argument `{first}`"));
    }
    let mut what = None;
    let mut yes = false;
    for arg in rest {
        match arg.as_str() {
            "--yes" => yes = true,
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            other if what.is_none() => what = Some(other.to_string()),
            other => {
                return Err(format!(
                    "`disk clear` takes one thing, and got `{other}` too"
                ));
            }
        }
    }
    let what = what.ok_or("`disk clear` needs `cache` or a run")?;
    Ok(DiskArgs::Clear {
        run: (what != "cache").then_some(what),
        yes,
    })
}

/// A size in binary units, as Settings shows it.
pub fn size(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

/// `collide disk` with this process's own environment. `args` are the arguments after `disk`.
pub fn run(args: &[String], cwd: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let paths = DaemonPaths::from_env(
        std::env::var(ROOT_ENV).ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    );
    match paths {
        Ok(paths) => {
            let terminal = std::io::stdin().is_terminal();
            let input = &mut std::io::stdin().lock();
            run_with(&paths, args, cwd, terminal, input, out, err)
        }
        Err(message) => {
            let _ = writeln!(err, "collide disk: {message}");
            exit::FAILED
        }
    }
}

/// Runs the command against the daemon at `paths`, from the folder `cwd`.
pub fn run_with(
    paths: &DaemonPaths,
    args: &[String],
    cwd: &Path,
    terminal: bool,
    input: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let args = match parse(args) {
        Ok(args) => args,
        Err(message) => {
            let _ = writeln!(err, "collide disk: {message}\n{USAGE}");
            return exit::USAGE;
        }
    };
    match command(paths, args, cwd, terminal, input, out, err) {
        Ok(code) => code,
        Err((code, message)) => {
            let _ = writeln!(err, "collide disk: {message}");
            code
        }
    }
}

fn command(
    paths: &DaemonPaths,
    args: DiskArgs,
    cwd: &Path,
    terminal: bool,
    input: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u8, (u8, String)> {
    ensure_running_from_cli(paths).map_err(|message| {
        (
            exit::FAILED,
            format!("the daemon is not running and did not start: {message}"),
        )
    })?;
    let mut client = OwnerClient::connect(paths, "collide disk").map_err(failed)?;
    let board = open_board_summary(&mut client, cwd)
        .map_err(failed)?
        .ok_or((exit::FAILED, "this folder is not a board".to_string()))?
        .id;
    let disk: WorkspaceDiskResult = client
        .call(
            "workspace.disk",
            &WorkspaceDiskParams {
                board: board.clone(),
            },
            Some(WAIT),
        )
        .map_err(failed)?;
    match args {
        DiskArgs::List => {
            list(&disk, out);
            Ok(exit::OK)
        }
        DiskArgs::Clear { run, yes } => {
            let (what, listed) = match &run {
                None => (
                    "The board's toolchain cache (cargo and pnpm) goes. The next run makes it again, which can \
                     take minutes."
                        .to_string(),
                    disk.cache.as_ref().map(|cache| cache.bytes),
                ),
                Some(run) => (
                    format!(
                        "The folders of run {run} go: its logs, its output, its temporary files, and any leftover \
                         worktree folder. Its commits and its record are kept."
                    ),
                    disk.runs
                        .iter()
                        .find(|entry| entry.run == *run)
                        .map(|entry| entry.bytes),
                ),
            };
            let _ = writeln!(out, "{what}");
            if let Some(bytes) = listed {
                let _ = writeln!(out, "Size: {}", size(bytes));
            }
            if !yes {
                if !terminal {
                    let _ = writeln!(err, "collide disk: no terminal to ask at; pass --yes");
                    return Ok(exit::REFUSED);
                }
                if !ask(input, out, "Clear it?") {
                    let _ = writeln!(out, "Nothing was cleared.");
                    return Ok(exit::OK);
                }
            }
            let result: WorkspaceClearResult = client
                .call(
                    "workspace.clear",
                    &WorkspaceClearParams { board, run },
                    Some(WAIT),
                )
                .map_err(failed)?;
            match result {
                WorkspaceClearResult::Cleared {} => {
                    let _ = writeln!(out, "Cleared.");
                    Ok(exit::OK)
                }
                WorkspaceClearResult::Refused { message } => {
                    Err((exit::REFUSED, format!("not cleared: {message}")))
                }
            }
        }
    }
}

fn failed(error: ClientError) -> (u8, String) {
    match error {
        ClientError::Rpc(error) if error.code == code::NOT_FOUND => (exit::ID, error.message),
        ClientError::Rpc(error) => (exit::FAILED, error.message),
        other => (exit::FAILED, other.to_string()),
    }
}

fn list(disk: &WorkspaceDiskResult, out: &mut dyn Write) {
    let mut line = |name: &str, bytes: u64, blocked: Option<&str>| {
        let note = blocked.map_or_else(String::new, |why| format!("  kept: {why}"));
        let _ = writeln!(out, "{name}  {}{note}", size(bytes));
    };
    match &disk.cache {
        Some(cache) => line("cache", cache.bytes, cache.blocked.as_deref()),
        None => line("cache", 0, None),
    }
    for run in &disk.runs {
        line(&run.run, run.bytes, run.blocked.as_deref());
    }
}
