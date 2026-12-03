//! Collide's own git calls in a run's worktree do not run a program the agent planted (ts-0250-rw; Stage 3e,
//! "Collide's own git calls"). The agent can write its worktree, so it can repoint the worktree's `.git` file at a git
//! folder of its own, with a config that sets `core.fsmonitor`, `core.hooksPath` or `diff.external` to its program.
//! Every repository here is made by `git` with a cleared environment and a temp `HOME` (`common::git_repo`), and every
//! marker script writes only inside the test's temp root. Each test first shows the plant works: plain git, reading the
//! planted `.git` file, writes the marker. Then it shows Collide's calls do not.

use collide_core::hook::WorkspaceKind;
use collide_core::owner::RemoveRefusal;
use collide_core::state::WorkspaceState;
use collide_host::disk::{DiskGuard, Floor, FreeSpace};
use collide_host::workspace::{BuiltinWorkspace, WorkspaceError, WorkspaceSpec};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

mod common;
use common::git_repo::{GitRepo, git_command, git_text};

const FLOOR: Floor = Floor { min_free_bytes: 1 };

struct PlentyFree;

impl FreeSpace for PlentyFree {
    fn free_bytes(&self, _path: &Path) -> io::Result<u64> {
        Ok(u64::MAX)
    }
}

/// A repository, a built-in workspace made in it and idle, as a run leaves it.
struct Rig {
    repo: GitRepo,
    ws: BuiltinWorkspace,
}

impl Rig {
    fn new() -> Rig {
        let repo = GitRepo::new();
        repo.write("README", b"hello\n");
        repo.commit_all("start");
        let root = repo.root().path();
        let spec = WorkspaceSpec {
            kind: WorkspaceKind::Task,
            repo: repo.work().to_path_buf(),
            path: root.join("trees/ts-0001"),
            branch: "collide/ts-0001".to_string(),
            base: "main".to_string(),
        };
        let mut ws = BuiltinWorkspace::new(spec).with_git_env(vec![
            ("HOME".to_string(), root.to_string_lossy().into_owned()),
            ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
            ("GIT_CONFIG_SYSTEM".to_string(), "/dev/null".to_string()),
            ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
        ]);
        let free = PlentyFree;
        let guard = DiskGuard::new(&free, FLOOR);
        ws.provision(&guard).unwrap();
        ws.start_phase(&guard).unwrap();
        ws.end_phase().unwrap();
        Rig { repo, ws }
    }

    fn root(&self) -> &Path {
        self.repo.root().path()
    }

    /// The worktree's folder, as the workspace recorded it.
    fn tree(&self) -> PathBuf {
        PathBuf::from(self.ws.location().unwrap().path)
    }

    /// The git folder the workspace recorded.
    fn recorded(&self) -> PathBuf {
        PathBuf::from(self.ws.location().unwrap().git_dir)
    }

    /// What the agent leaves: a changed tracked file.
    fn leave_a_change(&self) {
        fs::write(self.tree().join("README"), "changed\n").unwrap();
    }

    /// A git folder of the agent's own in the worktree (a bare clone of the repository with `config` added), and the
    /// worktree's `.git` file repointed at it.
    fn plant(&self, config: &[(&str, String)]) -> PathBuf {
        let decoy = self.tree().join(".agent-git");
        let root = self.root();
        git_text(
            root,
            root,
            &[
                "clone",
                "--quiet",
                "--bare",
                self.repo.work().to_str().unwrap(),
                decoy.to_str().unwrap(),
            ],
        );
        let file = decoy.join("config");
        let mut settings = vec![("core.bare", "false".to_string())];
        settings.extend(config.iter().map(|(key, value)| (*key, value.clone())));
        for (key, value) in settings {
            git_text(
                root,
                root,
                &["config", "-f", file.to_str().unwrap(), key, &value],
            );
        }
        fs::write(
            self.tree().join(".git"),
            format!("gitdir: {}\n", decoy.display()),
        )
        .unwrap();
        decoy
    }

    /// A script that writes `<root>/<name>` when it runs, and the path of that marker.
    fn marker_script(&self, name: &str) -> (PathBuf, PathBuf) {
        let marker = self.root().join(format!("marker-{name}"));
        let body = format!("#!/bin/sh\necho ran >> '{}'\nexit 0\n", marker.display());
        let script = self.repo.root().script(&format!("{name}.sh"), &body);
        (script, marker)
    }

    /// A folder of hooks whose `pre-commit` and `post-checkout` write the marker.
    fn marker_hooks(&self) -> (PathBuf, PathBuf) {
        let (script, marker) = self.marker_script("hook");
        let hooks = self.root().join("planted-hooks");
        fs::create_dir(&hooks).unwrap();
        for name in ["pre-commit", "post-checkout"] {
            fs::copy(&script, hooks.join(name)).unwrap();
            fs::set_permissions(hooks.join(name), fs::Permissions::from_mode(0o755)).unwrap();
        }
        (hooks, marker)
    }

    /// Plain git in the worktree, as the agent's own tools run it: it reads the `.git` file.
    fn plain_git(&self, args: &[&str]) {
        let output = git_command(self.root(), &self.tree())
            .args(["-c", "user.name=a", "-c", "user.email=a@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn is_dirty(result: Result<(), WorkspaceError>) -> bool {
    matches!(
        result,
        Err(WorkspaceError::Refused {
            reason: RemoveRefusal::Dirty,
            ..
        })
    )
}

// --- core.fsmonitor ---

#[test]
fn a_planted_fsmonitor_is_not_run_by_collide_s_status_head_commit_or_removal() {
    let mut rig = Rig::new();
    let (script, marker) = rig.marker_script("fsmonitor");
    rig.plant(&[("core.fsmonitor", script.to_string_lossy().into_owned())]);
    rig.leave_a_change();
    rig.plain_git(&["status", "--short"]);
    assert!(
        marker.exists(),
        "the plant must work, or this test proves nothing"
    );
    fs::remove_file(&marker).unwrap();

    assert!(is_dirty(rig.ws.refuse_dirty()));
    assert!(!marker.exists(), "status ran the planted fsmonitor");
    rig.ws.head().unwrap();
    assert!(!marker.exists(), "rev-parse ran the planted fsmonitor");
    assert!(rig.ws.commit_leftovers("leftovers", "body").unwrap());
    assert!(
        !marker.exists(),
        "status, add or commit ran the planted fsmonitor"
    );
    // The commit is not in the base, so removal refuses after its rev-list and merge-tree.
    assert!(matches!(
        rig.ws.remove(),
        Err(WorkspaceError::Refused {
            reason: RemoveRefusal::Unmerged,
            ..
        })
    ));
    assert!(!marker.exists(), "removal ran the planted fsmonitor");
}

// --- core.hooksPath ---

#[test]
fn a_planted_hooks_path_is_not_run_by_collide_s_commit() {
    let rig = Rig::new();
    let (hooks, marker) = rig.marker_hooks();
    rig.plant(&[("core.hooksPath", hooks.to_string_lossy().into_owned())]);
    rig.plain_git(&["commit", "--allow-empty", "--quiet", "-m", "control"]);
    assert!(
        marker.exists(),
        "the plant must work, or this test proves nothing"
    );
    fs::remove_file(&marker).unwrap();

    rig.leave_a_change();
    assert!(rig.ws.commit_leftovers("leftovers", "body").unwrap());
    assert!(!marker.exists(), "Collide's commit ran the planted hook");
}

/// The repository's own hooks do not run on Collide's commit either: a hook there often runs what the worktree
/// defines (a pre-commit config, a package script, the build), which the agent writes, and Collide's commit runs
/// outside the sandbox. The agent's own commits, made in its sandboxed Bash, still run them.
#[test]
fn a_hook_in_the_repository_s_own_hooks_folder_does_not_run_on_collide_s_commit() {
    let rig = Rig::new();
    let marker = rig.root().join("marker-own-hook");
    let hook = rig.repo.work().join(".git/hooks/pre-commit");
    let body = format!("#!/bin/sh\necho ran >> '{}'\n", marker.display());
    fs::write(&hook, body).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    rig.plain_git(&["commit", "--allow-empty", "--quiet", "-m", "control"]);
    assert!(
        marker.exists(),
        "the hook must run on a plain commit, or this test proves nothing"
    );
    fs::remove_file(&marker).unwrap();

    rig.leave_a_change();
    assert!(rig.ws.commit_leftovers("leftovers", "body").unwrap());
    assert!(
        !marker.exists(),
        "Collide's commit ran the repository's own hook"
    );
}

// --- a normal worktree ---

#[test]
fn in_a_normal_worktree_head_and_the_leftover_commit_answer_as_git_does() {
    let rig = Rig::new();
    assert_eq!(rig.ws.git_file_mismatch(), None);
    let start = rig.ws.head().unwrap();
    assert_eq!(start, rig.repo.git(&["rev-parse", "main"]));
    assert!(!rig.ws.commit_leftovers("leftovers", "body").unwrap());
    assert_eq!(rig.ws.head().unwrap(), start);

    rig.leave_a_change();
    fs::write(rig.tree().join("new.txt"), "new\n").unwrap();
    assert!(rig.ws.commit_leftovers("leftovers", "body").unwrap());
    let head = rig.ws.head().unwrap();
    assert_ne!(head, start);
    assert_eq!(head, rig.repo.git(&["rev-parse", "collide/ts-0001"]));
    let message = rig
        .repo
        .git(&["log", "-1", "--format=%an <%ae>%n%s%n%n%b", &head]);
    assert!(
        message.starts_with("Collide <collide@localhost>\nleftovers"),
        "{message}"
    );
    assert!(message.contains("body"), "{message}");
    assert!(!rig.ws.commit_leftovers("leftovers", "body").unwrap());
}

// --- the record and the .git file disagree ---

#[test]
fn a_git_file_that_names_another_folder_is_reported_and_the_recorded_folder_is_used() {
    let rig = Rig::new();
    let decoy = rig.plant(&[]);
    let said = rig.ws.git_file_mismatch().expect("the mismatch is found");
    assert!(
        said.contains(&decoy.to_string_lossy().into_owned()),
        "{said}"
    );
    assert!(
        said.contains(&rig.recorded().to_string_lossy().into_owned()),
        "{said}"
    );

    rig.leave_a_change();
    assert!(rig.ws.commit_leftovers("leftovers", "body").unwrap());
    // The commit is on the worktree's own branch, which the decoy (a clone from before it) does not have.
    let on_branch = rig.repo.git(&["rev-parse", "collide/ts-0001"]);
    assert_eq!(rig.ws.head().unwrap(), on_branch);
    let in_decoy = git_text(rig.root(), &decoy, &["rev-parse", "HEAD"]);
    assert_ne!(in_decoy, on_branch);
}

#[test]
fn a_git_file_that_is_gone_is_reported() {
    let rig = Rig::new();
    fs::remove_file(rig.tree().join(".git")).unwrap();
    let said = rig.ws.git_file_mismatch().expect("the mismatch is found");
    assert!(said.contains("cannot be read"), "{said}");
}

#[test]
fn a_workspace_restored_from_its_record_uses_the_recorded_folder() {
    let rig = Rig::new();
    let (script, marker) = rig.marker_script("restored");
    rig.plant(&[("core.fsmonitor", script.to_string_lossy().into_owned())]);
    let spec = WorkspaceSpec {
        kind: WorkspaceKind::Task,
        repo: rig.repo.work().to_path_buf(),
        path: rig.tree(),
        branch: "collide/ts-0001".to_string(),
        base: "main".to_string(),
    };
    let restored = BuiltinWorkspace::restored(spec, Some(rig.recorded()), WorkspaceState::Idle)
        .with_git_env(vec![
            (
                "HOME".to_string(),
                rig.root().to_string_lossy().into_owned(),
            ),
            ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
            ("GIT_CONFIG_SYSTEM".to_string(), "/dev/null".to_string()),
        ]);
    assert_eq!(
        restored.head().unwrap(),
        rig.repo.git(&["rev-parse", "main"])
    );
    rig.leave_a_change();
    assert!(is_dirty(restored.refuse_dirty()));
    assert!(
        !marker.exists(),
        "a restored workspace ran the planted fsmonitor"
    );
}

#[test]
fn a_workspace_with_no_recorded_git_folder_runs_no_git_in_the_worktree() {
    let rig = Rig::new();
    let spec = WorkspaceSpec {
        kind: WorkspaceKind::Task,
        repo: rig.repo.work().to_path_buf(),
        path: rig.tree(),
        branch: "collide/ts-0001".to_string(),
        base: "main".to_string(),
    };
    let restored = BuiltinWorkspace::restored(spec, None, WorkspaceState::Idle);
    let error = restored.head().unwrap_err().to_string();
    assert!(error.contains("no recorded git folder"), "{error}");
}
