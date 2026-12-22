//! Copy-on-write clones of a folder tree on Linux, with the `FICLONE` ioctl (ts-0335-wx).
//!
//! Linux has no call that clones a folder, as macOS's `clonefile(2)` does, so the tree is walked and each file is
//! reflinked on its own. Btrfs, bcachefs and XFS (made with `reflink=1`) take it; another filesystem, or a target on
//! another volume, refuses the first file. Nothing here copies a file's bytes, and a refusal leaves nothing behind.
//!
//! As with `clonefile(2)`: a link at the root of the tree is followed, a link inside it is made again as it is and
//! never followed, and modes and the times of files are kept (cargo's fingerprints compare times). Extended attributes
//! and owners are not kept.

use std::fs::{self, DirBuilder, File, FileTimes, OpenOptions, Permissions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, symlink};
use std::path::Path;

/// Clones the folder `from` as the new folder `to`. An [`io::ErrorKind::Unsupported`] error is a volume that cannot.
pub(crate) fn clone_tree(from: &Path, to: &Path) -> io::Result<()> {
    let from = fs::canonicalize(from)?;
    // Outside the clean-up below: a `to` that is there already is not this call's to delete.
    make_dir(to)?;
    fill_dir(&from, to).map_err(|error| match fs::remove_dir_all(to) {
        Ok(()) => error,
        // Not `Unsupported`, which would say that the volume was skipped and the folder is absent.
        Err(left) => io::Error::other(format!(
            "{error}; the partial clone {} could not be deleted: {left}",
            to.display()
        )),
    })
}

fn make_dir(path: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(path)
}

/// Clones what `from` holds into the folder `to`, then gives `to` the mode and time of `from`.
fn fill_dir(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            make_dir(&target)?;
            fill_dir(&source, &target)?;
        } else if kind.is_symlink() {
            symlink(fs::read_link(&source)?, &target)?;
        } else if kind.is_file() {
            clone_file(&source, &target)?;
        } else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("{} is not a file, a folder or a link", source.display()),
            ));
        }
    }
    // Last: writing the entries moves the time, and a read-only mode would refuse them.
    let meta = fs::metadata(from)?;
    File::open(to)?.set_times(FileTimes::new().set_modified(meta.modified()?))?;
    fs::set_permissions(to, Permissions::from_mode(meta.permissions().mode()))
}

fn clone_file(from: &Path, to: &Path) -> io::Result<()> {
    // A file swapped for a link after the folder was read is refused, not followed.
    let source = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(from)?;
    let target = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(to)?;
    // SAFETY: both descriptors are open for the call; `FICLONE` takes the source descriptor by value.
    let rc = unsafe { libc::ioctl(target.as_raw_fd(), libc::FICLONE as _, source.as_raw_fd()) };
    if rc != 0 {
        return Err(refusal(io::Error::last_os_error()));
    }
    let meta = source.metadata()?;
    target.set_times(FileTimes::new().set_modified(meta.modified()?))?;
    target.set_permissions(meta.permissions())
}

/// Names the errors by which a volume says it has no reflinks: `ioctl_ficlone(2)` lists `EOPNOTSUPP`, `EXDEV` and
/// `EINVAL`, and a filesystem that does not know the call answers `ENOTTY`.
fn refusal(error: io::Error) -> io::Error {
    match error.raw_os_error() {
        Some(libc::EOPNOTSUPP | libc::EXDEV | libc::EINVAL | libc::ENOTTY | libc::ENOSYS) => {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("the volume cannot clone files copy-on-write: {error}"),
            )
        }
        _ => error,
    }
}
