//! What [`SystemClone`] promises on every platform that clones (ts-0335-wx), on a real volume.
//!
//! macOS's temp folder is on APFS. On Linux the clone tests need a volume with reflinks, named by
//! `COLLIDE_COW_DIR` (a Btrfs, XFS or bcachefs mount), and are ignored in a normal run:
//!
//! ```sh
//! COLLIDE_COW_DIR=/mnt/btrfs cargo test -p collide-host --test clone_tree -- --include-ignored
//! ```
#![cfg(any(target_os = "macos", target_os = "linux"))]

use collide_host::toolchain_cache::{CloneTree, SystemClone};
use std::fs::{self, File, FileTimes, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

struct Folder(PathBuf);

impl Folder {
    fn under(parent: &Path, label: &str) -> Self {
        let dir = parent.join(format!("collide-clone-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn on_cow_volume(label: &str) -> Self {
        let parent = if cfg!(target_os = "macos") {
            std::env::temp_dir()
        } else {
            PathBuf::from(
                std::env::var("COLLIDE_COW_DIR").expect("COLLIDE_COW_DIR names a reflink volume"),
            )
        };
        Self::under(&parent, label)
    }

    /// `from/`, with a nested file, and `to`, which does not exist.
    fn tree(&self) -> (PathBuf, PathBuf) {
        let from = self.0.join("from");
        fs::create_dir_all(from.join("debug/deps")).unwrap();
        fs::write(from.join("debug/deps/lib.a"), "template").unwrap();
        (from, self.0.join("to"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
#[cfg_attr(target_os = "linux", ignore = "needs COLLIDE_COW_DIR")]
fn a_change_to_the_clone_never_reaches_the_source() {
    let folder = Folder::on_cow_volume("isolated");
    let (from, to) = folder.tree();
    SystemClone.clone_tree(&from, &to).unwrap();
    assert_eq!(fs::read(to.join("debug/deps/lib.a")).unwrap(), b"template");

    fs::write(to.join("debug/deps/lib.a"), "changed").unwrap();
    fs::write(to.join("debug/new.o"), "new").unwrap();

    assert_eq!(
        fs::read(from.join("debug/deps/lib.a")).unwrap(),
        b"template"
    );
    assert!(!from.join("debug/new.o").exists());
}

#[test]
#[cfg_attr(target_os = "linux", ignore = "needs COLLIDE_COW_DIR")]
fn the_mode_and_time_of_a_file_are_kept() {
    let folder = Folder::on_cow_volume("meta");
    let (from, to) = folder.tree();
    let old = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789);
    let tool = from.join("debug/deps/lib.a");
    fs::set_permissions(&tool, Permissions::from_mode(0o555)).unwrap();
    File::open(&tool)
        .unwrap()
        .set_times(FileTimes::new().set_modified(old))
        .unwrap();

    SystemClone.clone_tree(&from, &to).unwrap();

    let file = fs::metadata(to.join("debug/deps/lib.a")).unwrap();
    assert_eq!(file.permissions().mode() & 0o777, 0o555);
    assert_eq!(file.modified().unwrap(), old);
}

#[test]
#[cfg_attr(target_os = "linux", ignore = "needs COLLIDE_COW_DIR")]
fn a_link_inside_the_tree_stays_a_link_and_what_it_names_is_not_cloned() {
    let folder = Folder::on_cow_volume("link");
    let (from, to) = folder.tree();
    fs::create_dir(folder.0.join("outside")).unwrap();
    symlink("../outside", from.join("escape")).unwrap();

    SystemClone.clone_tree(&from, &to).unwrap();

    assert_eq!(
        fs::read_link(to.join("escape")).unwrap(),
        Path::new("../outside")
    );
}

#[test]
#[cfg_attr(target_os = "linux", ignore = "needs COLLIDE_COW_DIR")]
fn a_target_that_is_there_is_refused_and_kept() {
    let folder = Folder::on_cow_volume("exists");
    let (from, to) = folder.tree();
    fs::create_dir(&to).unwrap();
    fs::write(to.join("mine"), "keep").unwrap();

    let error = SystemClone.clone_tree(&from, &to).unwrap_err();

    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(fs::read(to.join("mine")).unwrap(), b"keep");
}

/// The proof that no bytes are copied: a clone of 64 MiB takes almost none of the volume's free space.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs COLLIDE_COW_DIR"]
fn a_clone_shares_its_blocks_with_the_source() {
    let folder = Folder::on_cow_volume("shared");
    let (from, to) = folder.tree();
    let bytes: Vec<u8> = (0..64u32 << 20)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    fs::write(from.join("big"), bytes).unwrap();
    let free = || {
        assert!(
            std::process::Command::new("sync")
                .status()
                .unwrap()
                .success()
        );
        let out = std::process::Command::new("df")
            .args(["--output=avail", "-B1"])
            .arg(&folder.0)
            .output()
            .unwrap();
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .nth(1)
            .unwrap()
            .trim()
            .parse::<u64>()
            .unwrap()
    };
    let before = free();
    SystemClone.clone_tree(&from, &to).unwrap();
    let used = before.saturating_sub(free());
    assert!(used < 8 << 20, "the clone took {used} bytes");
}

/// `/dev/shm` is tmpfs, which has no reflinks, so this runs on every Linux.
#[cfg(target_os = "linux")]
#[test]
fn a_volume_without_reflinks_is_unsupported_and_nothing_is_left() {
    let folder = Folder::under(Path::new("/dev/shm"), "tmpfs");
    let (from, to) = folder.tree();
    let error = SystemClone.clone_tree(&from, &to).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported, "{error}");
    assert!(!to.exists());
}
