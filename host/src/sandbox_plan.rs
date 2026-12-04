//! Builds a run's [`SandboxPlan`] (ts-0249-zx; Stage 3e, "The snapshot's sandbox settings"): the guard mode, the real
//! paths, the hosts and the hook program's path, as the Claude adapter renders them into the snapshot's settings.
//!
//! Every path in the plan is a real path, resolved with the filesystem: `/tmp` and `/var` are links into `/private` on
//! macOS, and the sandbox compares real paths, so a link in a path would deny what it was meant to allow. The part of
//! a path that does not exist yet (a run's temp folder before it is made, a glob's stem) is kept as written, under the
//! real form of the part that does.
//!
//! The board's extra write paths are read here from the person's own files and nowhere else ([`read_write_paths`]):
//! `core` refuses the key in the repo's file, and this reads no repo file.

use crate::settings_files::{read_config_file, user_config_dir};
use crate::sysproc::daemon_uid;
use crate::toolchain_cache;
use collide_core::guard_mode::GuardMode;
use collide_core::resolve::is_safe_token;
use collide_core::run_write_paths::{RUN_WRITE_PATHS_KEY, check_write_path, split_write_path};
use collide_core::sandbox_plan::{SandboxPlan, ToolchainWrites};
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::path::{Component, Path, PathBuf};

/// What the plan is made from: the run's own paths and the daemon's, as the daemon has them (not yet resolved).
pub struct PlanInputs<'a> {
    pub mode: GuardMode,
    pub worktree: &'a Path,
    /// The worktree's own git folder: `<main checkout>/.git/worktrees/<name>`.
    pub worktree_git_dir: &'a Path,
    pub run_temp: &'a Path,
    /// The board's private toolchain cache folder ([`crate::toolchain_cache`]); `None` for a run with no board.
    pub toolchain_cache: Option<&'a Path>,
    /// The board's extra write paths as the person wrote them ([`read_write_paths`]).
    pub write_paths: &'a [String],
    pub hosts: &'a [String],
    pub guard_hook: &'a Path,
    pub daemon_socket: &'a Path,
    pub home: &'a Path,
    pub data_dir: &'a Path,
    pub workspaces_dir: &'a Path,
    pub run_dir: &'a Path,
    pub token_file: &'a Path,
}

/// The plan for `inputs`, every path resolved. Refused, naming what it was, when a path cannot be resolved or the
/// worktree's git folder is not `<.git>/worktrees/<name>`.
pub fn build(inputs: &PlanInputs) -> Result<SandboxPlan, String> {
    let real = |what: &str, path: &Path| -> Result<PathBuf, String> {
        real_path(path).map_err(|error| format!("the {what} `{}`: {error}", path.display()))
    };
    let worktree_git_dir = real("worktree's git folder", inputs.worktree_git_dir)?;
    let (git_dir, worktree_name) = split_worktree_git_dir(&worktree_git_dir)?;
    let mut write_paths = Vec::new();
    for entry in inputs.write_paths {
        write_paths.push(resolve_write_path(entry)?);
    }
    let toolchain = match inputs.toolchain_cache {
        Some(cache) => {
            let mut lock_folders = Vec::new();
            for folder in toolchain_cache::lock_folders(daemon_uid()) {
                lock_folders.push(toolchain_cache::real_lock_folder(&folder)?);
            }
            Some(ToolchainWrites {
                cache: real("board's toolchain cache", cache)?,
                lock_folders,
            })
        }
        None => None,
    };
    Ok(SandboxPlan {
        mode: inputs.mode,
        worktree: real("worktree", inputs.worktree)?,
        git_dir,
        worktree_name,
        run_temp: real("run's temp folder", inputs.run_temp)?,
        toolchain,
        write_paths,
        hosts: inputs.hosts.to_vec(),
        guard_hook: real("hook program", inputs.guard_hook)?,
        daemon_socket: real("daemon's socket", inputs.daemon_socket)?,
        home: real("home folder", inputs.home)?,
        uid: daemon_uid(),
        data_dir: real("data folder", inputs.data_dir)?,
        workspaces_dir: real("workspaces folder", inputs.workspaces_dir)?,
        run_dir: real("run's folder", inputs.run_dir)?,
        token_file: real("CLI token file", inputs.token_file)?,
        blank_env: Vec::new(),
    })
}

/// `<main checkout>/.git` and `<name>` from `<main checkout>/.git/worktrees/<name>`.
pub(crate) fn split_worktree_git_dir(worktree_git_dir: &Path) -> Result<(PathBuf, String), String> {
    let not_linked = || {
        format!(
            "the worktree's git folder `{}` is not `<repository>/.git/worktrees/<name>`, so the \
             sandbox cannot name what a commit in it writes",
            worktree_git_dir.display()
        )
    };
    let name = worktree_git_dir
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(not_linked)?;
    let worktrees = worktree_git_dir.parent().ok_or_else(not_linked)?;
    if worktrees.file_name() != Some(OsStr::new("worktrees")) {
        return Err(not_linked());
    }
    let git_dir = worktrees.parent().ok_or_else(not_linked)?;
    Ok((git_dir.to_path_buf(), name.to_string()))
}

/// `path` with every link resolved, as far as the path exists. The rest, which does not exist yet, is joined on as
/// written, so a folder that is about to be made has the real form of its parent. A `..` in that rest is refused.
pub fn real_path(path: &Path) -> io::Result<PathBuf> {
    let mut rest: Vec<&OsStr> = Vec::new();
    let mut at = path;
    loop {
        match std::fs::canonicalize(at) {
            Ok(mut real) => {
                real.extend(rest.iter().rev());
                return Ok(real);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let Some(name) = at.file_name() else {
                    return Err(error);
                };
                rest.push(name);
                at = at.parent().ok_or(error)?;
            }
            Err(error) => return Err(error),
        }
    }
}

/// A checked entry with the folder before its glob resolved: `/tmp/cdt-**` is `/private/tmp/cdt-**`.
fn resolve_write_path(entry: &str) -> Result<String, String> {
    let (folder, rest) = split_write_path(entry).ok_or_else(|| {
        let problem = check_write_path(entry).err();
        format!(
            "`{RUN_WRITE_PATHS_KEY}`: {entry:?} {}",
            problem.map_or_else(|| "is not a write path".to_string(), |p| p.to_string())
        )
    })?;
    let folder = Path::new(&folder);
    if folder.components().any(|part| part == Component::ParentDir) {
        return Err(format!("`{RUN_WRITE_PATHS_KEY}`: {entry:?} has a `..`"));
    }
    let real = real_path(folder).map_err(|error| {
        format!("`{RUN_WRITE_PATHS_KEY}`: the folder of {entry:?} cannot be resolved: {error}")
    })?;
    Ok(format!("{}/{rest}", real.display()))
}

/// The board's extra write paths from the user's files, as written: `~/.config/collide/config.yaml` for every board
/// and `~/.config/collide/boards/<board-id>/config.yaml` for one (`board` is `None` for a run with no board). The two
/// lists together, each once, in the order of the files. An entry that is not absolute or does not end in `**`, and a
/// file that is there and wrong, are an error naming the file and the key, so a run does not start with a list it
/// could not read.
pub fn read_write_paths(home: Option<&Path>, board: Option<&str>) -> Result<Vec<String>, String> {
    let Some(home) = home.filter(|home| !home.as_os_str().is_empty()) else {
        return Ok(Vec::new());
    };
    let dir = user_config_dir(home);
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    let mut add = |path: &Path| -> Result<(), String> {
        for entry in read_config_file(path)?
            .run
            .write_paths
            .into_iter()
            .flatten()
        {
            check_write_path(&entry).map_err(|problem| {
                format!(
                    "{}: `{RUN_WRITE_PATHS_KEY}`: {entry:?} {problem}",
                    path.display()
                )
            })?;
            if seen.insert(entry.clone()) {
                entries.push(entry);
            }
        }
        Ok(())
    };
    add(&dir.join("config.yaml"))?;
    match board {
        Some(board) if is_safe_token(board) => {
            add(&dir.join("boards").join(board).join("config.yaml"))?;
        }
        Some(board) => {
            return Err(format!(
                "the board id `{board}` is not a safe token, so its settings file is not read"
            ));
        }
        None => {}
    }
    Ok(entries)
}
