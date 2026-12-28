//! The folders a run that is over leaves on disk (ts-0560-cc): `runs/<run>`, its logs and temporary files, and
//! `workspaces/<name>`, its worktree. Accept and discard remove the worktree, so what a settled run usually has left
//! is the first.
//!
//! Nothing is deleted while it may hold work: a run whose work is neither merged nor thrown away is refused, unless it
//! never had a worktree or has none left. A re-prompted run's worktree passed to the run that followed it, so it is
//! settled when that run is, and the folder is counted and removed with that run only. A worktree is removed only
//! through [`BuiltinWorkspace::remove`], which refuses one with changes or commits that are not merged.

use super::{FileRuns, Live, locked};
use crate::phases::Phases;
use crate::workspace::{BuiltinWorkspace, disk_use};
use collide_core::resolve::is_safe_token;
use collide_core::state::WorkspaceState;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

/// What a run has on disk.
#[derive(Debug)]
pub struct RunFolders {
    pub bytes: u64,
    /// Why they cannot be deleted.
    pub blocked: Option<String>,
}

const UNSETTLED: &str =
    "its work is not merged or discarded. Accept or discard it in the Queue first";

impl FileRuns {
    /// The size of the folders of `run`, which is over, and why they cannot be deleted. `settled` holds the runs whose
    /// work was merged or thrown away.
    pub fn run_folders(&self, run: &str, settled: &HashSet<String>) -> RunFolders {
        let mut bytes = size_of(&self.config.runs_dir.join(run));
        match self.live_of(run) {
            Some(live) => {
                let live = locked(&live);
                if followed_by(&live).is_none() {
                    let name = live.ctx.workspace_name();
                    bytes += size_of(&self.config.workspaces_dir.join(name));
                }
            }
            None => bytes += size_of(&self.config.workspaces_dir.join(run)),
        }
        RunFolders {
            bytes,
            blocked: (!self.is_settled(run, settled)).then(|| UNSETTLED.to_string()),
        }
    }

    /// Deletes the folders of `run`, which is over. An `Err` is why not.
    pub fn clear_run_folders(
        &self,
        phases: &Phases,
        run: &str,
        settled: &HashSet<String>,
    ) -> Result<(), String> {
        if !is_safe_token(run) {
            return Err(format!("{run:?} is not a run's name"));
        }
        if !self.is_settled(run, settled) {
            return Err(UNSETTLED.to_string());
        }
        match self.live_of(run) {
            Some(live) => {
                let mut live = locked(&live);
                if followed_by(&live).is_none() {
                    let removed = self.remove_unkept_worktree(phases, &mut live);
                    self.sync(&mut live);
                    removed?;
                }
            }
            None => {
                let worktree = self.config.workspaces_dir.join(run);
                if worktree.exists() {
                    return Err(format!(
                        "its worktree is still at {}, and Collide has no record to remove it safely",
                        worktree.display()
                    ));
                }
            }
        }
        delete_run_dir(&self.config.runs_dir.join(run))
    }

    /// Whether nothing of `run`'s work would be lost.
    fn is_settled(&self, run: &str, settled: &HashSet<String>) -> bool {
        if settled.contains(run) {
            return true;
        }
        let Some(live) = self.live_of(run) else {
            return !self.config.workspaces_dir.join(run).exists();
        };
        // The run's lock is let go before the next one's is taken.
        let next = {
            let live = locked(&live);
            match followed_by(&live) {
                Some(next) => next.to_string(),
                None => return has_no_worktree(&live.workspace),
            }
        };
        self.is_settled(&next, settled)
    }

    /// Removes a worktree that is left with nothing to keep it: a settled run's, when its removal at accept failed, or
    /// a refused start's. One that holds work is refused.
    pub(super) fn remove_unkept_worktree(
        &self,
        phases: &Phases,
        live: &mut Live,
    ) -> Result<(), String> {
        if has_no_worktree(&live.workspace) {
            return Ok(());
        }
        let before = live.workspace.state();
        let path = live.ctx.workspace_path.clone();
        let removed = self.leaving.during(&path, || live.workspace.remove());
        self.record_removal(phases, live, before);
        removed.map_err(|error| format!("its worktree was not removed: {error}"))
    }
}

fn followed_by(live: &Live) -> Option<&str> {
    live.ctx.quick.as_ref()?.followed_by.as_deref()
}

/// `provisioning` and `failed` mean no worktree was made, and `removed` that it is gone.
fn has_no_worktree(workspace: &BuiltinWorkspace) -> bool {
    matches!(
        workspace.state(),
        WorkspaceState::Provisioning | WorkspaceState::Failed | WorkspaceState::Removed
    )
}

/// The bytes of a folder, or 0 when there is none or it cannot be read.
fn size_of(path: &Path) -> u64 {
    disk_use(path).unwrap_or(0)
}

/// Deletes a run's folder by its exact path. A link in its place is refused without being followed, and a folder that
/// is not there is not an error.
fn delete_run_dir(dir: &Path) -> Result<(), String> {
    let failed = |error: io::Error| format!("{} was not deleted: {error}", dir.display());
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(dir).map_err(failed),
        Ok(_) => Err(format!(
            "{} was not deleted, because it is not a folder",
            dir.display()
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failed(error)),
    }
}
