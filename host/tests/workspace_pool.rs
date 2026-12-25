//! Integration tests for APFS `clonefile` template worktree seeding and warm standby pool (ts-0321-cf).

use collide_host::disk::{DiskError, DiskGuard, Floor, FreeSpace};
use collide_host::os::fs::symlink;
use collide_host::toolchain_cache::{CloneTree, SystemClone};
use collide_host::workspace_pool::{
    PoolError, SeedOutcome, WarmPool, ensure_template, seed_artifacts, validate_seed_path,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let id = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("collide-wpool-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(collide_host::os::fs::canonicalize(&dir).unwrap_or(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct FixedFree(u64);

impl FreeSpace for FixedFree {
    fn free_bytes(&self, _path: &Path) -> io::Result<u64> {
        Ok(self.0)
    }
}

static PLENTY_FREE: FixedFree = FixedFree(50 * 1024 * 1024 * 1024);
static LOW_FREE: FixedFree = FixedFree(1024);

/// What the system says for a volume that clones nothing.
fn unsupported() -> io::Error {
    #[cfg(unix)]
    let code = libc::ENOTSUP;
    #[cfg(windows)]
    let code = 50; // ERROR_NOT_SUPPORTED
    io::Error::from_raw_os_error(code)
}

struct UnsupportedClone;

impl CloneTree for UnsupportedClone {
    fn clone_tree(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        Err(unsupported())
    }
}

fn plenty_disk() -> DiskGuard<'static> {
    DiskGuard::new(&PLENTY_FREE, Floor::default())
}

fn low_disk() -> DiskGuard<'static> {
    DiskGuard::new(&LOW_FREE, Floor::default())
}

fn git_cmd(dir: &Path, args: &[&str]) -> String {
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
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_repo(dir: &Path) -> String {
    fs::create_dir_all(dir).unwrap();
    git_cmd(dir, &["init", "-q", "-b", "main"]);
    fs::write(dir.join(".gitignore"), "target/\nnode_modules/\n").unwrap();
    fs::write(dir.join("README.md"), "hello\n").unwrap();
    git_cmd(dir, &["add", "."]);
    git_cmd(dir, &["commit", "-q", "-m", "initial"]);
    git_cmd(dir, &["rev-parse", "HEAD"])
}

#[test]
fn validate_seed_path_rejects_traversal_absolute_and_git_paths() {
    assert!(validate_seed_path("target").is_ok());
    assert!(validate_seed_path("app/node_modules").is_ok());
    assert!(matches!(
        validate_seed_path(""),
        Err(PoolError::BadSeedPath { .. })
    ));
    assert!(matches!(
        validate_seed_path("/etc/passwd"),
        Err(PoolError::BadSeedPath { .. })
    ));
    assert!(matches!(
        validate_seed_path("../escape"),
        Err(PoolError::BadSeedPath { .. })
    ));
    assert!(matches!(
        validate_seed_path(".git"),
        Err(PoolError::BadSeedPath { .. })
    ));
    assert!(matches!(
        validate_seed_path("sub/.git/hooks"),
        Err(PoolError::BadSeedPath { .. })
    ));
}

#[test]
fn clonefile_seeding_is_strictly_one_way_and_isolated_from_template() {
    let tmp = TempDir::new("cow");
    let repo = tmp.0.join("repo");
    let pool_root = tmp.0.join("pool");
    let run_tree = tmp.0.join("run-worktree");
    let head = init_repo(&repo);
    let disk = plenty_disk();

    let template = ensure_template(&repo, &pool_root, "b-1", &head, &[], &disk).unwrap();
    // Populate ignored build artifacts inside the template.
    fs::create_dir_all(template.join("target/debug")).unwrap();
    fs::write(template.join("target/debug/lib.a"), "template-bytes").unwrap();
    fs::create_dir_all(template.join("node_modules/pkg")).unwrap();
    fs::write(template.join("node_modules/pkg/index.js"), "v1").unwrap();

    // Provision a fresh run worktree.
    git_cmd(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "collide/run-1",
            run_tree.to_str().unwrap(),
            &head,
        ],
    );

    let report = seed_artifacts(
        &template,
        &run_tree,
        &[
            "target".to_string(),
            "node_modules".to_string(),
            "missing_dir".to_string(),
        ],
        &SystemClone,
        &disk,
    )
    .unwrap();

    assert_eq!(report.entries.len(), 3);
    assert_eq!(report.entries[2].outcome, SeedOutcome::MissingInTemplate);

    if cfg!(target_os = "macos") {
        // On APFS macOS, both directories must clone via clonefile and isolate mutations.
        assert_eq!(report.entries[0].outcome, SeedOutcome::Cloned);
        assert_eq!(report.entries[1].outcome, SeedOutcome::Cloned);
        assert_eq!(
            fs::read_to_string(run_tree.join("target/debug/lib.a")).unwrap(),
            "template-bytes"
        );
        // Mutating the run worktree's artifacts MUST NOT mutate the template or user checkout.
        fs::write(run_tree.join("target/debug/lib.a"), "agent-mutated").unwrap();
        fs::write(run_tree.join("target/debug/new.o"), "new").unwrap();
        assert_eq!(
            fs::read_to_string(template.join("target/debug/lib.a")).unwrap(),
            "template-bytes"
        );
        assert!(!template.join("target/debug/new.o").exists());
        assert!(!repo.join("target").exists());
    }
}

#[test]
fn symlinks_in_template_are_refused_and_unsupported_volumes_fall_back_gracefully() {
    let tmp = TempDir::new("sym");
    let template = tmp.0.join("template");
    let dest = tmp.0.join("dest");
    let outside = tmp.0.join("outside");
    fs::create_dir_all(&template).unwrap();
    fs::create_dir_all(&dest).unwrap();
    fs::create_dir_all(&outside).unwrap();
    symlink(&outside, template.join("target")).unwrap();

    let disk = plenty_disk();
    let err = seed_artifacts(
        &template,
        &dest,
        &["target".to_string()],
        &SystemClone,
        &disk,
    )
    .unwrap_err();
    assert!(matches!(err, PoolError::SymlinkRefused { .. }), "{err}");
    assert!(!dest.join("target").exists());

    // Real directory on an unsupported volume falls back without byte copy or error.
    fs::create_dir_all(template.join("real_cache")).unwrap();
    fs::write(template.join("real_cache/data"), "ok").unwrap();
    let report = seed_artifacts(
        &template,
        &dest,
        &["real_cache".to_string()],
        &UnsupportedClone,
        &disk,
    )
    .unwrap();
    assert!(matches!(
        report.entries[0].outcome,
        SeedOutcome::UnsupportedVolume { .. }
    ));
    assert!(!dest.join("real_cache").exists());
}

#[test]
fn disk_floor_blocks_template_creation_and_seeding() {
    let tmp = TempDir::new("disk");
    let repo = tmp.0.join("repo");
    let pool_root = tmp.0.join("pool");
    let head = init_repo(&repo);
    let low = low_disk();

    let err = ensure_template(&repo, &pool_root, "b-1", &head, &[], &low).unwrap_err();
    assert!(matches!(err, PoolError::Disk(DiskError::Paused(_))));
}

#[test]
fn warm_pool_refills_checks_out_immediately_and_refills_again() {
    let tmp = TempDir::new("warm");
    let repo = tmp.0.join("repo");
    let pool_root = tmp.0.join("pool");
    let head = init_repo(&repo);
    let disk = plenty_disk();

    // Prime template with a warm artifact directory first.
    let template = ensure_template(&repo, &pool_root, "b-1", &head, &[], &disk).unwrap();
    fs::create_dir_all(template.join("node_modules/demo")).unwrap();
    fs::write(template.join("node_modules/demo/mod.js"), "ready").unwrap();

    let pool = WarmPool::new(pool_root.clone(), 2);
    let seeds = vec!["node_modules".to_string()];
    assert_eq!(pool.available("b-1"), 0);

    let created = pool
        .refill(&repo, "b-1", &head, &seeds, &[], &SystemClone, &disk)
        .unwrap();
    assert_eq!(created, 2);
    assert_eq!(pool.available("b-1"), 2);

    // Claim one slot into a run worktree on a new branch.
    let run_dest = tmp.0.join("runs/run-1");
    let git_dir = pool
        .checkout(&repo, "b-1", &run_dest, "collide/run-1", &head, &[])
        .unwrap()
        .expect("warm slot hit");
    assert!(git_dir.exists());
    assert_eq!(pool.available("b-1"), 1);
    assert_eq!(
        git_cmd(&run_dest, &["rev-parse", "--abbrev-ref", "HEAD"]),
        "collide/run-1"
    );
    if cfg!(target_os = "macos") {
        assert_eq!(
            fs::read_to_string(run_dest.join("node_modules/demo/mod.js")).unwrap(),
            "ready"
        );
    }

    // Refill tops back up to 2 slots (only 1 new slot created).
    let topped = pool
        .refill(&repo, "b-1", &head, &seeds, &[], &SystemClone, &disk)
        .unwrap();
    assert_eq!(topped, 1);
    assert_eq!(pool.available("b-1"), 2);

    // Prune cleans up standby slots.
    pool.prune_board(&repo, "b-1", &[]).unwrap();
    assert_eq!(pool.available("b-1"), 0);
}
