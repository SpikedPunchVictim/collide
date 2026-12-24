//! The worktrees Collide itself is removing, or has removed (ts-0551-gc). A run names its worktree here before accept or
//! discard deletes it, so that a source that can no longer read that folder is not reported as one that failed: nothing
//! is wrong, and nobody can act on it. A run's folder is never used again, so a name stays until the daemon ends, unless
//! the removal failed and the worktree is still there.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub struct Leaving(Mutex<BTreeSet<String>>);

impl Leaving {
    fn paths(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `remove`, which deletes the worktree at `path`, with the path named. A removal that fails takes it out.
    pub fn during<T, E>(&self, path: &str, remove: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        self.paths().insert(path.to_string());
        let removed = remove();
        if removed.is_err() {
            self.paths().remove(path);
        }
        removed
    }

    pub fn has(&self, path: &str) -> bool {
        self.paths().contains(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_named_while_it_is_removed_and_after() {
        let leaving = Leaving::default();
        let named = leaving.during("/w/run-1", || Ok::<_, ()>(leaving.has("/w/run-1")));
        assert_eq!(named, Ok(true));
        assert!(leaving.has("/w/run-1"));
        assert!(!leaving.has("/w/run-2"));
    }

    #[test]
    fn a_removal_that_fails_takes_the_path_out() {
        let leaving = Leaving::default();
        assert_eq!(
            leaving.during("/w/run-1", || Err::<(), _>("busy")),
            Err("busy")
        );
        assert!(!leaving.has("/w/run-1"));
    }
}
