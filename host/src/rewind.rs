//! Phase checkpoint rewind and per-phase diff inspection (ts-0328-ev).
//!
//! Lets the person rewind a paused or finished run's worktree branch back to any recorded phase checkpoint
//! (`end_head`), saving the overwritten head to a safety ref `refs/collide/rewind/<run>/<ts>` so no work is ever
//! irrecoverably lost. Strictly person-only and refused while a phase is actively executing.

use crate::workspace::Git;
use collide_core::change::ActorKind;
use collide_core::resolve::is_safe_token;
use collide_core::state::RunState;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Inputs for [`rewind_worktree`].
#[derive(Debug, Clone)]
pub struct RewindRequest {
    pub run_id: String,
    pub worktree: PathBuf,
    pub target_commit: String,
    pub current_state: RunState,
    pub actor: ActorKind,
}

/// Audit record returned by [`rewind_worktree`] for the run's event log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewindResult {
    pub previous_head: String,
    pub target_commit: String,
    /// Git ref preserving `previous_head` before the reset.
    pub safety_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewindError {
    /// Only a person may rewind a run's worktree.
    NotPerson,
    /// Cannot rewind while the run is actively executing.
    RunActive,
    /// Run id or commit sha failed validation.
    InvalidInput(String),
    /// Git failed to verify or reset the worktree.
    GitFailed(String),
}

impl fmt::Display for RewindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RewindError::NotPerson => {
                write!(f, "only a person may rewind a run's worktree")
            }
            RewindError::RunActive => {
                write!(
                    f,
                    "cannot rewind while the run is actively executing; stop or wait for pause first"
                )
            }
            RewindError::InvalidInput(msg) => f.write_str(msg),
            RewindError::GitFailed(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for RewindError {}

/// Rewinds `req.worktree` to `req.target_commit`, saving the previous `HEAD` under `refs/collide/rewind/<run>/<ts>`.
pub fn rewind_worktree(
    req: &RewindRequest,
    git_env: &[(String, String)],
) -> Result<RewindResult, RewindError> {
    if req.actor != ActorKind::Person {
        return Err(RewindError::NotPerson);
    }
    if matches!(req.current_state, RunState::Running {}) {
        return Err(RewindError::RunActive);
    }
    if !is_safe_token(&req.run_id) {
        return Err(RewindError::InvalidInput(format!(
            "run id `{}` is not a safe token",
            req.run_id
        )));
    }
    if req.target_commit.is_empty()
        || req.target_commit.starts_with('-')
        || !req.target_commit.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(RewindError::InvalidInput(format!(
            "target commit `{}` must be a hexadecimal git commit hash",
            req.target_commit
        )));
    }

    let git = Git::with_env(git_env.to_vec());
    let verified_target = git
        .text(
            &req.worktree,
            &[
                "rev-parse",
                "--verify",
                &format!("{}^{{commit}}", req.target_commit),
            ],
        )
        .map_err(|e| RewindError::InvalidInput(format!("unknown checkpoint commit: {e}")))?;

    let previous_head = git
        .text(&req.worktree, &["rev-parse", "--verify", "HEAD"])
        .map_err(|e| RewindError::GitFailed(format!("could not read current HEAD: {e}")))?;

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let safety_ref = format!("refs/collide/rewind/{}/{}", req.run_id, ts);

    git.run(&req.worktree, &["update-ref", &safety_ref, &previous_head])
        .map_err(|e| {
            RewindError::GitFailed(format!("could not write safety ref `{safety_ref}`: {e}"))
        })?;

    git.run(&req.worktree, &["reset", "--hard", &verified_target])
        .map_err(|e| RewindError::GitFailed(format!("could not reset worktree: {e}")))?;

    Ok(RewindResult {
        previous_head,
        target_commit: verified_target,
        safety_ref,
    })
}

/// Returns a per-phase diff summary (`git diff --stat <start_head>..<end_head>`) for a completed phase.
pub fn phase_diff_stat(
    worktree: &Path,
    start_head: &str,
    end_head: &str,
    git_env: &[(String, String)],
) -> Result<String, RewindError> {
    if start_head.starts_with('-') || end_head.starts_with('-') {
        return Err(RewindError::InvalidInput(
            "commit hashes must not start with `-`".to_string(),
        ));
    }
    let git = Git::with_env(git_env.to_vec());
    let range = format!("{start_head}..{end_head}");
    git.text(worktree, &["diff", "--stat", &range])
        .map_err(|e| RewindError::GitFailed(format!("could not compute phase diff `{range}`: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::non_empty::NonEmpty;
    use std::fs;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempRepo(PathBuf);

    impl TempRepo {
        fn new() -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "collide-rewind-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempRepo {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn clean_env() -> Vec<(String, String)> {
        vec![
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("HOME".into(), "/nonexistent".into()),
            ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
            ("GIT_CONFIG_SYSTEM".into(), "/dev/null".into()),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ]
    }

    fn git_out(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args([
                "-c",
                "user.name=test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(clean_env())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn rewinds_paused_worktree_preserves_safety_ref_and_enforces_actor_and_state() {
        let repo = TempRepo::new();
        git_out(&repo.0, &["init", "-q", "-b", "collide/run-1"]);
        fs::write(repo.0.join("app.txt"), "v1\n").unwrap();
        git_out(&repo.0, &["add", "."]);
        git_out(&repo.0, &["commit", "-q", "-m", "phase 1"]);
        let c1 = git_out(&repo.0, &["rev-parse", "HEAD"]);

        fs::write(repo.0.join("app.txt"), "v2 broken\n").unwrap();
        git_out(&repo.0, &["add", "."]);
        git_out(&repo.0, &["commit", "-q", "-m", "phase 2 regression"]);
        let c2 = git_out(&repo.0, &["rev-parse", "HEAD"]);

        // Per-phase diff stat works.
        let stat = phase_diff_stat(&repo.0, &c1, &c2, &clean_env()).unwrap();
        assert!(stat.contains("app.txt"), "{stat}");

        // Non-person actor is refused.
        let err = rewind_worktree(
            &RewindRequest {
                run_id: "run-1".into(),
                worktree: repo.0.clone(),
                target_commit: c1.clone(),
                current_state: RunState::Ended {
                    outcome: NonEmpty::new("done").unwrap(),
                },
                actor: ActorKind::Agent,
            },
            &clean_env(),
        )
        .unwrap_err();
        assert_eq!(err, RewindError::NotPerson);

        // Actively running state is refused.
        let err = rewind_worktree(
            &RewindRequest {
                run_id: "run-1".into(),
                worktree: repo.0.clone(),
                target_commit: c1.clone(),
                current_state: RunState::Running {},
                actor: ActorKind::Person,
            },
            &clean_env(),
        )
        .unwrap_err();
        assert_eq!(err, RewindError::RunActive);

        // Person rewind on ended run succeeds and preserves c2 in a safety ref.
        let res = rewind_worktree(
            &RewindRequest {
                run_id: "run-1".into(),
                worktree: repo.0.clone(),
                target_commit: c1.clone(),
                current_state: RunState::Ended {
                    outcome: NonEmpty::new("done").unwrap(),
                },
                actor: ActorKind::Person,
            },
            &clean_env(),
        )
        .unwrap();
        assert_eq!(res.previous_head, c2);
        assert_eq!(res.target_commit, c1);
        assert!(res.safety_ref.starts_with("refs/collide/rewind/run-1/"));
        assert_eq!(git_out(&repo.0, &["rev-parse", "HEAD"]), c1);
        assert_eq!(fs::read_to_string(repo.0.join("app.txt")).unwrap(), "v1\n");
        assert_eq!(git_out(&repo.0, &["rev-parse", &res.safety_ref]), c2);
    }
}
