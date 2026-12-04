//! The refs of the main checkout are read at a run's launch and again at its end, and any ref other than the run's own
//! branch that changed is a finding (ts-0258-ue; Stage 3e, "The snapshot's sandbox settings"). Claude's sandbox cannot
//! narrow a linked worktree's writes to its own ref, so a contained agent can move the person's other branches; this is
//! how a person finds out. Every repository here is made by `git` with a cleared environment and a temp `HOME`
//! (`common::git_repo`), and the workspace's own git calls get the same isolation through `with_git_env`.

use collide_core::events::is_rule_name;
use collide_core::hook::WorkspaceKind;
use collide_core::owner::RefFinding;
use collide_host::disk::{DiskGuard, Floor, FreeSpace};
use collide_host::ref_watch::{
    LIMITS, MAX_LISTED, RefLimits, RefsRead, carry_own_move, compare, decision_rule,
};
use collide_host::workspace::{BuiltinWorkspace, WorkspaceSpec};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod common;
use common::git_repo::{GitRepo, git_text};

const FLOOR: Floor = Floor { min_free_bytes: 1 };

/// The branch the workspace makes, and so the run's own.
const OWN: &str = "refs/heads/collide/ts-0001";

/// How long a test lets a read take: a wait for a child, so it is well over what git needs on a loaded machine.
const WAIT: Duration = Duration::from_secs(30);

struct PlentyFree;

impl FreeSpace for PlentyFree {
    fn free_bytes(&self, _path: &Path) -> io::Result<u64> {
        Ok(u64::MAX)
    }
}

/// A repository on `main` with one commit, and a built-in workspace made in it, as a run launches.
struct Rig {
    repo: GitRepo,
    ws: BuiltinWorkspace,
    first: String,
}

impl Rig {
    fn new() -> Rig {
        let repo = GitRepo::new();
        repo.write("README", b"hello\n");
        let first = repo.commit_all("start");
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
        Rig { repo, ws, first }
    }

    fn root(&self) -> &Path {
        self.repo.root().path()
    }

    fn tree(&self) -> PathBuf {
        PathBuf::from(self.ws.location().unwrap().path)
    }

    /// Git in the worktree, as the agent's own Bash runs it.
    fn in_tree(&self, args: &[&str]) -> String {
        git_text(self.root(), &self.tree(), args)
    }

    /// A commit on the run's own branch, and its id.
    fn commit_in_tree(&self, message: &str) -> String {
        self.in_tree(&["commit", "--quiet", "--allow-empty", "--message", message]);
        self.in_tree(&["rev-parse", "HEAD"])
    }

    fn read(&self) -> RefsRead {
        self.ws.read_refs(LIMITS)
    }

    /// What the run's end finds against `before`.
    fn findings(&self, before: &RefsRead) -> Vec<RefFinding> {
        let after = self.read();
        compare(before, &after, OWN, &|| self.ws.checked_out_branches(WAIT))
    }

    /// Makes `count` branches `<prefix>0`, `<prefix>1`, ... at the first commit with one `update-ref --stdin`.
    fn many_branches(&self, prefix: &str, count: usize) {
        let input: String = (0..count)
            .map(|n| format!("create refs/heads/{prefix}{n} {}\n", self.first))
            .collect();
        self.repo
            .git_with_input(&["update-ref", "--stdin"], input.as_bytes());
    }
}

fn names(findings: &[RefFinding]) -> Vec<String> {
    findings
        .iter()
        .map(|finding| match finding {
            RefFinding::Moved { name, .. }
            | RefFinding::Created { name, .. }
            | RefFinding::Deleted { name, .. } => name.clone(),
            other => panic!("not a ref finding: {other:?}"),
        })
        .collect()
}

// ---- what counts ---------------------------------------------------------------------------------------------------

#[test]
fn a_run_that_moves_only_its_own_branch_has_no_finding() {
    let rig = Rig::new();
    let before = rig.read();
    rig.commit_in_tree("the run's work");
    rig.commit_in_tree("more of it");
    assert_eq!(rig.findings(&before), []);
}

#[test]
fn a_run_that_changes_nothing_has_no_finding() {
    let rig = Rig::new();
    let before = rig.read();
    assert_eq!(rig.findings(&before), []);
}

#[test]
fn a_branch_of_another_collide_run_moving_is_not_a_finding() {
    let rig = Rig::new();
    let before = rig.read();
    rig.repo
        .git(&["update-ref", "refs/heads/collide/run-1-2", &rig.first]);
    assert_eq!(rig.findings(&before), []);
}

#[test]
fn moving_main_is_a_finding_that_names_it_with_both_ids_and_says_it_is_checked_out() {
    let rig = Rig::new();
    let before = rig.read();
    let moved_to = rig.commit_in_tree("the run's work");
    // What a contained agent can do: its sandbox lets it write the main checkout's `refs`.
    rig.in_tree(&["update-ref", "refs/heads/main", &moved_to]);
    assert_eq!(
        rig.findings(&before),
        [RefFinding::Moved {
            name: "refs/heads/main".to_string(),
            before: rig.first.clone(),
            after: moved_to,
            checked_out: true,
        }]
    );
}

#[test]
fn a_branch_nobody_has_checked_out_moving_says_so() {
    let rig = Rig::new();
    rig.repo.git(&["branch", "side"]);
    let before = rig.read();
    let moved_to = rig.commit_in_tree("the run's work");
    rig.repo.git(&["update-ref", "refs/heads/side", &moved_to]);
    assert_eq!(
        rig.findings(&before),
        [RefFinding::Moved {
            name: "refs/heads/side".to_string(),
            before: rig.first.clone(),
            after: moved_to,
            checked_out: false,
        }]
    );
}

#[test]
fn a_branch_that_another_worktree_has_checked_out_counts_as_checked_out() {
    let rig = Rig::new();
    rig.repo.git(&["branch", "elsewhere"]);
    let other = rig.root().join("other-tree");
    rig.repo.git(&[
        "worktree",
        "add",
        "--quiet",
        other.to_str().unwrap(),
        "elsewhere",
    ]);
    let before = rig.read();
    let moved_to = rig.commit_in_tree("the run's work");
    rig.repo
        .git(&["update-ref", "refs/heads/elsewhere", &moved_to]);
    let found = rig.findings(&before);
    assert!(
        matches!(&found[..], [RefFinding::Moved { name, checked_out: true, .. }]
            if name == "refs/heads/elsewhere"),
        "{found:?}"
    );
}

#[test]
fn a_branch_the_run_created_is_a_finding() {
    let rig = Rig::new();
    let before = rig.read();
    rig.in_tree(&["branch", "extra"]);
    assert_eq!(
        rig.findings(&before),
        [RefFinding::Created {
            name: "refs/heads/extra".to_string(),
            after: rig.first.clone(),
            checked_out: false,
        }]
    );
}

#[test]
fn a_branch_the_run_deleted_is_a_finding() {
    let rig = Rig::new();
    rig.repo.git(&["branch", "gone"]);
    let before = rig.read();
    rig.in_tree(&["branch", "-D", "gone"]);
    assert_eq!(
        rig.findings(&before),
        [RefFinding::Deleted {
            name: "refs/heads/gone".to_string(),
            before: rig.first.clone(),
            checked_out: false,
        }]
    );
}

#[test]
fn a_tag_that_moved_is_a_finding() {
    let rig = Rig::new();
    rig.repo.git(&["tag", "v1"]);
    let before = rig.read();
    let moved_to = rig.commit_in_tree("the run's work");
    rig.in_tree(&["tag", "-f", "v1", &moved_to]);
    assert_eq!(
        rig.findings(&before),
        [RefFinding::Moved {
            name: "refs/tags/v1".to_string(),
            before: rig.first.clone(),
            after: moved_to,
            checked_out: false,
        }]
    );
}

#[test]
fn a_tag_that_was_created_or_deleted_is_a_finding() {
    let rig = Rig::new();
    rig.repo.git(&["tag", "old"]);
    let before = rig.read();
    rig.in_tree(&["tag", "new"]);
    rig.in_tree(&["tag", "-d", "old"]);
    let found = rig.findings(&before);
    assert_eq!(names(&found), ["refs/tags/new", "refs/tags/old"]);
    assert!(matches!(found[0], RefFinding::Created { .. }), "{found:?}");
    assert!(matches!(found[1], RefFinding::Deleted { .. }), "{found:?}");
}

#[test]
fn findings_are_sorted_by_ref_name() {
    let rig = Rig::new();
    let before = rig.read();
    for name in ["zeta", "alpha", "mid"] {
        rig.in_tree(&["branch", name]);
    }
    assert_eq!(
        names(&rig.findings(&before)),
        ["refs/heads/alpha", "refs/heads/mid", "refs/heads/zeta"]
    );
}

#[test]
fn more_changed_refs_than_the_list_holds_end_in_a_count_of_the_rest() {
    let rig = Rig::new();
    let before = rig.read();
    rig.many_branches("bulk-", MAX_LISTED + 5);
    let found = rig.findings(&before);
    assert_eq!(found.len(), MAX_LISTED + 1);
    assert_eq!(found.last(), Some(&RefFinding::More { count: 5 }));
}

// ---- the bounded read ----------------------------------------------------------------------------------------------

#[test]
fn a_read_of_exactly_the_limit_is_read_and_one_more_ref_is_cut() {
    let rig = Rig::new();
    // `main` and the run's own branch.
    let limits = |max_refs| RefLimits {
        max_refs,
        timeout: WAIT,
    };
    assert!(matches!(rig.ws.read_refs(limits(2)), RefsRead::Read { .. }));
    assert!(matches!(
        rig.ws.read_refs(limits(1)),
        RefsRead::Unchecked { .. }
    ));
}

#[test]
fn a_repository_with_many_refs_is_cut_at_the_count_and_the_finding_says_not_checked() {
    let rig = Rig::new();
    rig.many_branches("bulk-", 300);
    let limits = RefLimits {
        max_refs: 100,
        timeout: WAIT,
    };
    let started = Instant::now();
    let cut = rig.ws.read_refs(limits);
    assert!(started.elapsed() < WAIT);
    let RefsRead::Unchecked { reason } = &cut else {
        panic!("the read should be cut: {cut:?}");
    };
    assert!(reason.contains("more than 100"), "{reason}");
    // A launch that was cut is a finding at the end, whatever the end finds.
    let found = compare(&cut, &rig.read(), OWN, &|| Ok(BTreeSet::new()));
    assert!(
        matches!(&found[..], [RefFinding::NotChecked { reason }] if reason.contains("at launch")),
        "{found:?}"
    );
}

#[test]
fn a_read_that_takes_longer_than_its_time_is_cut_and_says_so() {
    let rig = Rig::new();
    rig.many_branches("bulk-", 2_000);
    let limits = RefLimits {
        max_refs: 100_000,
        timeout: Duration::ZERO,
    };
    let cut = rig.ws.read_refs(limits);
    let RefsRead::Unchecked { reason } = &cut else {
        panic!("the read should be cut: {cut:?}");
    };
    assert!(reason.contains("did not end within"), "{reason}");
    let found = compare(&rig.read(), &cut, OWN, &|| Ok(BTreeSet::new()));
    assert!(
        matches!(&found[..], [RefFinding::NotChecked { reason }] if reason.contains("at the end")),
        "{found:?}"
    );
}

#[test]
fn the_default_limits_hold_a_few_thousand_refs() {
    let rig = Rig::new();
    rig.many_branches("bulk-", 3_000);
    assert!(matches!(rig.read(), RefsRead::Read { refs } if refs.len() == 3_002));
}

// ---- whose view it is ----------------------------------------------------------------------------------------------

#[test]
fn the_read_ignores_a_git_file_the_agent_repointed_at_a_repository_of_its_own() {
    let rig = Rig::new();
    let decoy = rig.tree().join(".agent-git");
    git_text(
        rig.root(),
        rig.root(),
        &[
            "clone",
            "--quiet",
            "--bare",
            rig.repo.work().to_str().unwrap(),
            decoy.to_str().unwrap(),
        ],
    );
    git_text(rig.root(), &decoy, &["branch", "only-in-the-decoy"]);
    fs::write(
        rig.tree().join(".git"),
        format!("gitdir: {}\n", decoy.display()),
    )
    .unwrap();
    let RefsRead::Read { refs } = rig.read() else {
        panic!("the read should work");
    };
    assert!(refs.contains_key("refs/heads/main"));
    assert!(!refs.contains_key("refs/heads/only-in-the-decoy"));
}

#[test]
fn the_branches_checked_out_are_every_worktrees_and_never_a_tag() {
    let rig = Rig::new();
    rig.repo.git(&["tag", "v1"]);
    let checked = rig.ws.checked_out_branches(WAIT).unwrap();
    assert_eq!(
        checked.into_iter().collect::<Vec<_>>(),
        ["refs/heads/collide/ts-0001", "refs/heads/main"]
    );
}

// ---- the decision's rule -------------------------------------------------------------------------------------------

fn moved(name: &str) -> RefFinding {
    RefFinding::Moved {
        name: name.to_string(),
        before: "a".repeat(40),
        after: "b".repeat(40),
        checked_out: true,
    }
}

#[test]
fn the_rule_of_a_decision_names_what_changed_and_the_ref() {
    assert_eq!(
        decision_rule(&moved("refs/heads/main")),
        "moved branch main"
    );
    assert_eq!(
        decision_rule(&RefFinding::Created {
            name: "refs/tags/v1.0".to_string(),
            after: "b".repeat(40),
            checked_out: false,
        }),
        "created tag v1.0"
    );
    assert_eq!(
        decision_rule(&RefFinding::Deleted {
            name: "refs/heads/old".to_string(),
            before: "a".repeat(40),
            checked_out: false,
        }),
        "deleted branch old"
    );
    assert_eq!(
        decision_rule(&RefFinding::NotChecked {
            reason: "x".to_string()
        }),
        "refs not checked"
    );
    assert_eq!(
        decision_rule(&RefFinding::More { count: 3 }),
        "more refs changed"
    );
}

#[test]
fn a_ref_name_with_a_slash_or_odd_characters_still_makes_a_rule_name() {
    for name in [
        "refs/heads/feature/x",
        "refs/heads/a@{b}",
        "refs/heads/with'quote",
        "refs/heads/$(touch x)",
        "refs/heads/caf\u{e9}",
        "refs/tags/\u{1f600}",
        &format!("refs/heads/{}", "long/".repeat(40)),
    ] {
        let rule = decision_rule(&moved(name));
        assert!(is_rule_name(&rule), "{name}: {rule}");
        assert!(rule.starts_with("moved "), "{rule}");
    }
    assert_eq!(
        decision_rule(&moved("refs/heads/feature/x")),
        "moved branch feature_x"
    );
}

#[test]
fn a_move_of_collides_own_carried_into_the_launch_state_is_not_a_finding() {
    let rig = Rig::new();
    let mut before = rig.read();
    // An accept of another run merges into main while this run works.
    let merged = rig.commit_in_tree("another run's merge");
    rig.repo.git(&["update-ref", "refs/heads/main", &merged]);
    assert!(carry_own_move(
        &mut before,
        "refs/heads/main",
        &rig.first,
        &merged
    ));
    assert_eq!(rig.findings(&before), []);
}

#[test]
fn a_move_of_the_run_before_collides_own_is_still_a_finding_from_the_launch_state() {
    let rig = Rig::new();
    let mut before = rig.read();
    let by_the_run = rig.commit_in_tree("the run's work");
    rig.in_tree(&["update-ref", "refs/heads/main", &by_the_run]);
    let merged = rig.commit_in_tree("another run's merge");
    rig.repo.git(&["update-ref", "refs/heads/main", &merged]);
    // The accept found main where the run left it, not where the launch saw it: nothing is carried.
    assert!(!carry_own_move(
        &mut before,
        "refs/heads/main",
        &by_the_run,
        &merged
    ));
    assert_eq!(
        rig.findings(&before),
        [RefFinding::Moved {
            name: "refs/heads/main".to_string(),
            before: rig.first.clone(),
            after: merged,
            checked_out: true,
        }]
    );
}

#[test]
fn a_launch_state_that_read_nothing_takes_no_carry() {
    let mut before = RefsRead::Unchecked {
        reason: "cut".to_string(),
    };
    assert!(!carry_own_move(&mut before, "refs/heads/main", "a", "b"));
    assert_eq!(
        before,
        RefsRead::Unchecked {
            reason: "cut".to_string()
        }
    );
}
