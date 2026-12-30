//! Real-git tests for `landing: observed` and the landed rule (ts-0371-an):
//! merge, rebase/cherry-pick, squash, near misses that must not land, `protectedPaths` Queue items, and unlanded work.

use collide_core::domain::{Run, RunTask};
use collide_core::engine::{LandedBy, observe_landing};
use collide_core::owner::QueueKind;
use collide_core::resolve::{ImplementationRef, ResolvedImplementations};
use collide_core::state::RunState;
use collide_host::observed_landing::{BranchCheck, observe_branch};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct TempRepo {
    dir: PathBuf,
    worktrees: Vec<PathBuf>,
}

impl TempRepo {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "collide-observed-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let repo = Self {
            dir,
            worktrees: Vec::new(),
        };
        repo.git(&["init", "-b", "main"]);
        repo.git(&["config", "user.email", "test@collide.test"]);
        repo.git(&["config", "user.name", "Collide Test"]);
        repo.write("base.txt", "line 1\nline 2\nline 3\n");
        repo.commit("initial");
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.dir, args)
    }

    fn write(&self, rel: &str, content: &str) {
        let path = self.dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn commit(&self, msg: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-m", msg]);
        self.head()
    }

    fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"])
    }

    fn add_worktree(&mut self, branch: &str, start: &str) -> PathBuf {
        let wt = self.dir.with_file_name(format!(
            "{}-wt-{}",
            self.dir.file_name().unwrap().to_string_lossy(),
            branch.replace('/', "-")
        ));
        let _ = fs::remove_dir_all(&wt);
        self.git(&["worktree", "add", "-b", branch, wt.to_str().unwrap(), start]);
        self.worktrees.push(wt.clone());
        wt
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        for wt in &self.worktrees {
            let _ = fs::remove_dir_all(wt);
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("LC_ALL", "C")
        .output()
        .expect("git must run");
    assert!(
        out.status.success(),
        "git {} failed in {}:\nstdout: {}\nstderr: {}",
        args.join(" "),
        dir.display(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write_in(dir: &Path, rel: &str, content: &str) {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn ended_run(task: &str) -> Run {
    Run {
        id: "run-observed".to_string(),
        tasks: vec![RunTask {
            key: task.to_string(),
            path: None,
            status: "doing".to_string(),
        }],
        line: "main".to_string(),
        snapshot_commit: "0000".to_string(),
        workflow: "pack/session".to_string(),
        launch: BTreeMap::new(),
        workspace: None,
        implementations: ResolvedImplementations {
            workspace: ImplementationRef::Builtin,
            integrate: None,
        },
        chain_base: None,
        rounds: BTreeMap::new(),
        state: RunState::Ended {
            outcome: "closed".to_string().try_into().unwrap(),
        },
        fingerprint: BTreeMap::new(),
        annotations: Vec::new(),
        experiment: None,
    }
}

#[test]
fn merge_commit_and_fast_forward_land_by_ancestry_and_flag_protected_paths() {
    // 1. Non-fast-forward merge commit touching a protected path.
    let repo = TempRepo::new("merge-noff");
    let base = repo.head();
    repo.git(&["checkout", "-b", "feat/merge"]);
    repo.write("feature.txt", "new feature\n");
    repo.write(".agents/rule.md", "updated rule\n");
    repo.commit("add feature and rule");
    repo.git(&["checkout", "main"]);
    repo.write("other.txt", "unrelated on main\n");
    repo.commit("unrelated main commit");
    repo.git(&["merge", "--no-ff", "feat/merge", "-m", "merge feat/merge"]);

    let obs = observe_branch(&BranchCheck {
        repo: &repo.dir,
        line_ref: "main",
        branch: "feat/merge",
        base: Some(&base),
        worktree: None,
        git_dir: None,
        task: Some("ts-merge".to_string()),
    })
    .unwrap();
    assert_eq!(obs.landed, Some(LandedBy::Ancestry));
    assert_eq!(obs.unlanded_commits, 0);
    assert!(obs.changed_files.contains(&"feature.txt".to_string()));
    assert!(obs.changed_files.contains(&".agents/rule.md".to_string()));

    let res = observe_landing(
        &ended_run("ts-merge"),
        &[obs],
        &[".agents/**".to_string()],
        1_000,
    );
    assert_eq!(res.landed_tasks.len(), 1);
    assert_eq!(res.landed_tasks[0].task, "ts-merge");
    assert_eq!(res.landed_tasks[0].by, LandedBy::Ancestry);
    assert_eq!(res.queue_items.len(), 1);
    assert_eq!(res.queue_items[0].kind, QueueKind::Acknowledge);
    assert_eq!(res.queue_items[0].detail.as_deref(), Some(".agents/rule.md"));

    // 2. Fast-forward merge followed by an unrelated merge on `main` still reports the FF branch's files.
    let repo_ff = TempRepo::new("merge-ff");
    let base_ff = repo_ff.head();
    repo_ff.git(&["checkout", "-b", "feat/ff"]);
    repo_ff.write("ff.txt", "fast forward\n");
    repo_ff.commit("ff work");
    repo_ff.git(&["checkout", "main"]);
    repo_ff.git(&["merge", "--ff-only", "feat/ff"]);
    // Unrelated merge after the FF merge must not be mistaken for the merge of feat/ff.
    repo_ff.git(&["checkout", "-b", "feat/later"]);
    repo_ff.write("later.txt", "later\n");
    repo_ff.commit("later work");
    repo_ff.git(&["checkout", "main"]);
    repo_ff.write("main2.txt", "main 2\n");
    repo_ff.commit("main 2");
    repo_ff.git(&["merge", "--no-ff", "feat/later", "-m", "merge later"]);

    let obs_ff = observe_branch(&BranchCheck {
        repo: &repo_ff.dir,
        line_ref: "main",
        branch: "feat/ff",
        base: Some(&base_ff),
        worktree: None,
        git_dir: None,
        task: Some("ts-ff".to_string()),
    })
    .unwrap();
    assert_eq!(obs_ff.landed, Some(LandedBy::Ancestry));
    assert_eq!(obs_ff.changed_files, vec!["ff.txt"]);
}

#[test]
fn rebase_and_cherry_pick_land_by_patch() {
    let repo = TempRepo::new("rebase");
    let base = repo.head();
    repo.git(&["checkout", "-b", "feat/rebase"]);
    repo.write("one.txt", "first\n");
    repo.commit("commit one");
    repo.write("two.txt", "second\n");
    repo.commit("commit two");

    repo.git(&["checkout", "main"]);
    repo.write("other.txt", "main moved\n");
    repo.commit("main moved");

    // Rebase a copy so `feat/rebase` still points at the pre-rebase commits, as a worktree branch would.
    repo.git(&["checkout", "-b", "feat/rebase-onto-main", "feat/rebase"]);
    repo.git(&["rebase", "main"]);
    repo.git(&["checkout", "main"]);
    repo.git(&["merge", "--ff-only", "feat/rebase-onto-main"]);

    let obs = observe_branch(&BranchCheck {
        repo: &repo.dir,
        line_ref: "main",
        branch: "feat/rebase",
        base: Some(&base),
        worktree: None,
        git_dir: None,
        task: Some("ts-rebase".to_string()),
    })
    .unwrap();
    assert_eq!(obs.landed, Some(LandedBy::Patch));
    assert_eq!(obs.unlanded_commits, 0);
    assert_eq!(obs.changed_files, vec!["one.txt", "two.txt"]);

    let res = observe_landing(&ended_run("ts-rebase"), &[obs], &[], 1_000);
    assert_eq!(res.landed_tasks.len(), 1);
    assert_eq!(res.landed_tasks[0].by, LandedBy::Patch);
    assert!(res.landed_tasks[0].by.allows_reap());
    assert!(res.queue_items.is_empty());
}

#[test]
fn squash_merge_lands_as_inferred_and_never_allows_reap() {
    let repo = TempRepo::new("squash");
    let base = repo.head();
    repo.git(&["checkout", "-b", "feat/squash"]);
    repo.write("alpha.txt", "alpha\n");
    repo.commit("alpha");
    repo.write("beta.txt", "beta\n");
    repo.commit("beta");

    repo.git(&["checkout", "main"]);
    repo.write("other.txt", "main moved\n");
    repo.commit("main moved");
    repo.git(&["merge", "--squash", "feat/squash"]);
    repo.commit("squash feat/squash");

    let obs = observe_branch(&BranchCheck {
        repo: &repo.dir,
        line_ref: "main",
        branch: "feat/squash",
        base: Some(&base),
        worktree: None,
        git_dir: None,
        task: Some("ts-squash".to_string()),
    })
    .unwrap();
    assert_eq!(obs.landed, Some(LandedBy::Inferred));
    assert_eq!(obs.unlanded_commits, 0);
    assert_eq!(obs.changed_files, vec!["alpha.txt", "beta.txt"]);
    assert!(!obs.landed.unwrap().allows_reap());

    let res = observe_landing(
        &ended_run("ts-squash"),
        &[obs],
        &["beta.txt".to_string()],
        1_000,
    );
    assert_eq!(res.landed_tasks.len(), 1);
    assert_eq!(res.landed_tasks[0].by, LandedBy::Inferred);
    assert_eq!(res.queue_items.len(), 1);
    assert_eq!(res.queue_items[0].kind, QueueKind::Acknowledge);
    assert!(res.queue_items[0].title.contains("inferred"));
}

#[test]
fn near_misses_do_not_land_and_raise_unlanded_queue_item() {
    // Near miss 1: only 1 of 2 commits landed (partial cherry-pick).
    let repo = TempRepo::new("near-miss-partial");
    let base = repo.head();
    repo.git(&["checkout", "-b", "feat/partial"]);
    repo.write("one.txt", "first\n");
    let c1 = repo.commit("commit one");
    repo.write("two.txt", "second\n");
    repo.commit("commit two");

    repo.git(&["checkout", "main"]);
    repo.git(&["cherry-pick", &c1]);

    let obs = observe_branch(&BranchCheck {
        repo: &repo.dir,
        line_ref: "main",
        branch: "feat/partial",
        base: Some(&base),
        worktree: None,
        git_dir: None,
        task: Some("ts-partial".to_string()),
    })
    .unwrap();
    assert_eq!(obs.landed, None);
    assert_eq!(obs.unlanded_commits, 1);
    assert!(obs.has_unlanded_work());

    let res = observe_landing(&ended_run("ts-partial"), &[obs], &[], 1_000);
    assert!(res.landed_tasks.is_empty());
    assert_eq!(res.queue_items.len(), 1);
    assert_eq!(res.queue_items[0].kind, QueueKind::Conflict);
    let detail = res.queue_items[0].detail.as_deref().unwrap();
    assert!(detail.contains("feat/partial"), "{detail}");
    assert!(detail.contains("1 unlanded commit"), "{detail}");

    // Near miss 2: squashed onto main and then reverted.
    let repo_rev = TempRepo::new("near-miss-reverted");
    let base_rev = repo_rev.head();
    repo_rev.git(&["checkout", "-b", "feat/reverted"]);
    repo_rev.write("a.txt", "new a\n");
    repo_rev.commit("a");
    repo_rev.write("b.txt", "new b\n");
    repo_rev.commit("b");
    repo_rev.git(&["checkout", "main"]);
    repo_rev.git(&["merge", "--squash", "feat/reverted"]);
    repo_rev.commit("squash reverted");
    repo_rev.git(&["revert", "--no-edit", "HEAD"]);

    let obs_rev = observe_branch(&BranchCheck {
        repo: &repo_rev.dir,
        line_ref: "main",
        branch: "feat/reverted",
        base: Some(&base_rev),
        worktree: None,
        git_dir: None,
        task: Some("ts-reverted".to_string()),
    })
    .unwrap();
    assert_eq!(obs_rev.landed, None);
    assert!(obs_rev.unlanded_commits > 0);

    // Near miss 3: branch with same file changed differently.
    let repo_diff = TempRepo::new("near-miss-diff");
    let base_diff = repo_diff.head();
    repo_diff.git(&["checkout", "-b", "feat/different"]);
    repo_diff.write("base.txt", "branch version\n");
    repo_diff.commit("branch edit");
    repo_diff.git(&["checkout", "main"]);
    repo_diff.write("base.txt", "main version\n");
    repo_diff.commit("main edit");

    let obs_diff = observe_branch(&BranchCheck {
        repo: &repo_diff.dir,
        line_ref: "main",
        branch: "feat/different",
        base: Some(&base_diff),
        worktree: None,
        git_dir: None,
        task: Some("ts-diff".to_string()),
    })
    .unwrap();
    assert_eq!(obs_diff.landed, None);
    assert_eq!(obs_diff.unlanded_commits, 1);

    // Near miss 4: empty branch with zero commits past `base` never lands.
    let repo_empty = TempRepo::new("near-miss-empty");
    let base_empty = repo_empty.head();
    repo_empty.git(&["branch", "feat/empty", &base_empty]);
    repo_empty.write("other.txt", "main moved\n");
    repo_empty.commit("main moved");

    let obs_empty = observe_branch(&BranchCheck {
        repo: &repo_empty.dir,
        line_ref: "main",
        branch: "feat/empty",
        base: Some(&base_empty),
        worktree: None,
        git_dir: None,
        task: Some("ts-empty".to_string()),
    })
    .unwrap();
    assert_eq!(obs_empty.landed, None);
    assert_eq!(obs_empty.unlanded_commits, 0);

    // Near miss 5: branch commits change and reverts it back (zero net diff).
    let repo_noop = TempRepo::new("near-miss-noop");
    let base_noop = repo_noop.head();
    repo_noop.git(&["checkout", "-b", "feat/noop"]);
    repo_noop.write("temp.txt", "temp\n");
    repo_noop.commit("add temp");
    fs::remove_file(repo_noop.dir.join("temp.txt")).unwrap();
    repo_noop.commit("remove temp");
    repo_noop.git(&["checkout", "main"]);

    let obs_noop = observe_branch(&BranchCheck {
        repo: &repo_noop.dir,
        line_ref: "main",
        branch: "feat/noop",
        base: Some(&base_noop),
        worktree: None,
        git_dir: None,
        task: Some("ts-noop".to_string()),
    })
    .unwrap();
    assert_eq!(obs_noop.landed, None);
    assert!(obs_noop.unlanded_commits > 0);
}

#[test]
fn landed_branch_with_uncommitted_worktree_changes_raises_queue_item() {
    let mut repo = TempRepo::new("dirty-wt");
    let base = repo.head();
    let wt = repo.add_worktree("feat/dirty", &base);
    write_in(&wt, "done.txt", "committed\n");
    git_in(&wt, &["add", "-A"]);
    git_in(&wt, &["commit", "-m", "committed work"]);
    repo.git(&["merge", "--no-ff", "feat/dirty", "-m", "merge feat/dirty"]);

    // Leave uncommitted untracked work inside the worktree.
    write_in(&wt, "leftover.txt", "not committed\n");
    let git_dir = PathBuf::from(git_in(&wt, &["rev-parse", "--absolute-git-dir"]));

    let obs = observe_branch(&BranchCheck {
        repo: &repo.dir,
        line_ref: "main",
        branch: "feat/dirty",
        base: Some(&base),
        worktree: Some(&wt),
        git_dir: Some(&git_dir),
        task: Some("ts-dirty".to_string()),
    })
    .unwrap();
    assert_eq!(obs.landed, Some(LandedBy::Ancestry));
    assert_eq!(obs.uncommitted_files, vec!["leftover.txt"]);
    assert!(obs.has_unlanded_work());

    let res = observe_landing(&ended_run("ts-dirty"), &[obs], &[], 1_000);
    assert_eq!(res.landed_tasks.len(), 1);
    assert_eq!(res.queue_items.len(), 1);
    assert_eq!(res.queue_items[0].kind, QueueKind::Conflict);
    let detail = res.queue_items[0].detail.as_deref().unwrap();
    assert!(detail.contains("leftover.txt"), "{detail}");
    assert!(detail.contains("1 uncommitted file"), "{detail}");
}

#[test]
fn renaming_protected_file_keeps_original_path_and_raises_queue_item() {
    let repo = TempRepo::new("rename-protected");
    repo.write(".agents/rule.md", "line 1\nline 2\nline 3\nline 4\n");
    let base = repo.commit("add protected rule");

    repo.git(&["checkout", "-b", "feat/move-rule"]);
    repo.git(&["mv", ".agents/rule.md", "notes.md"]);
    repo.commit("move rule out of protected path");
    repo.git(&["checkout", "main"]);
    repo.write("other.txt", "unrelated on main\n");
    repo.commit("unrelated main commit");
    repo.git(&["merge", "--no-ff", "feat/move-rule", "-m", "merge move-rule"]);

    let obs = observe_branch(&BranchCheck {
        repo: &repo.dir,
        line_ref: "main",
        branch: "feat/move-rule",
        base: Some(&base),
        worktree: None,
        git_dir: None,
        task: Some("ts-rename".to_string()),
    })
    .unwrap();
    assert_eq!(obs.landed, Some(LandedBy::Ancestry));
    assert!(
        obs.changed_files.contains(&".agents/rule.md".to_string()),
        "changed_files={:?}",
        obs.changed_files
    );
    assert!(
        obs.changed_files.contains(&"notes.md".to_string()),
        "changed_files={:?}",
        obs.changed_files
    );

    let res = observe_landing(
        &ended_run("ts-rename"),
        &[obs],
        &[".agents/**".to_string()],
        1_000,
    );
    assert_eq!(res.landed_tasks.len(), 1);
    assert_eq!(res.queue_items.len(), 1);
    assert_eq!(res.queue_items[0].kind, QueueKind::Acknowledge);
    assert_eq!(res.queue_items[0].detail.as_deref(), Some(".agents/rule.md"));
}
