//! A board's private toolchain cache (ts-0257-gs; Stage 3e, "The snapshot's sandbox settings"; open question 24).
//!
//! A run's toolchains (cargo, pnpm) write their caches. The person's own caches stay read-only to a run, so an entry a
//! run poisons never reaches the person's builds; each board gets caches of its own, which its runs write:
//! `<data folder>/toolchains/<board>/`, made when the board's first run starts.
//!
//! **How it starts** (owner, 2026-12-02, on the measurement of `ts-0243-zv`): a clone of each of the person's caches
//! the board's toolchains use, one [`CloneTree`] call per folder. A volume without clones, or a cache
//! on another volume, refuses it, and that folder starts empty and fills from the registries. A cache the person
//! does not have starts empty the same way. Nothing here copies a file: [`CloneTree`] has no copy to fall back to,
//! since a plain copy of the caches is about 20 GB. The person's caches are never given to a run read-only either:
//! pnpm cannot install from them.
//!
//! The names (the four variables, the folders, where each clone lands) are one table, [`ROWS`], each with its reason.
//! The person's caches are found by [`PersonCaches`], from the base environment and the home, and read by nothing but
//! [`SystemClone`].
//!
//! The disk floor is read before anything is made ([`Before::Cache`]): under it the run pauses and nothing is cloned.
//!
//! A clone takes minutes (ts-0260-rt), so the daemon makes the cache off the request path ([`pending`], [`ensure`]),
//! and a clone is whole before it is a cache folder: it lands under a temporary name and is renamed into place.

use crate::disk::{Before, DiskError, DiskGuard, DiskPause};
use crate::os::fs::DirBuilderExt;
use crate::sandbox_plan::real_path;
use collide_core::resolve::is_safe_token;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The folder of the data folder that holds one cache folder for each board.
pub const CACHES_DIR: &str = "toolchains";

/// Which of the person's caches a row clones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `$CARGO_HOME/registry`: the crates index and the downloaded crates.
    CargoRegistry,
    /// pnpm's content store.
    PnpmStore,
    /// pnpm's metadata cache.
    PnpmMetadata,
    /// pnpm's own engine store, where it keeps the versions of itself a repo pins (`$PNPM_HOME/package-manager-store`;
    /// pnpm 11, seen on the measuring machine at 0.4 GB, `ts-0243-zv`).
    PnpmEngine,
}

/// One toolchain variable and the folder of the board's cache it names.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// The person's cache this row's folder starts as a clone of.
    pub source: Source,
    /// The variable the agent's environment sets to the folder.
    pub variable: &'static str,
    /// The folder, under the board's cache.
    pub folder: &'static str,
    /// Where the clone lands inside the folder; empty is the folder itself. The rest of the folder (what the person's
    /// cache sits beside) is not cloned.
    pub clone_at: &'static str,
    pub reason: &'static str,
}

/// The four toolchain variables, in the order the cache is made. `pnpm_config_store_dir` is the name pnpm 11 reads
/// (it ignores `npm_config_store_dir`); `pnpm_config_cache_dir` and `PNPM_HOME` are needed offline too, or the pnpm
/// that switches to the version the repo pins waits on Claude's proxy and fails (`ts-0243-zv`, measured).
pub const ROWS: [Row; 4] = [
    Row {
        source: Source::CargoRegistry,
        variable: "CARGO_HOME",
        folder: "cargo",
        clone_at: "registry",
        reason: "cargo's registry index and crates; the person's `bin` and `credentials.toml` are not cloned",
    },
    Row {
        source: Source::PnpmStore,
        variable: "pnpm_config_store_dir",
        folder: "pnpm-store",
        clone_at: "",
        reason: "pnpm's content store; its index is a SQLite file that must be writable, so it cannot be read-only",
    },
    Row {
        source: Source::PnpmMetadata,
        variable: "pnpm_config_cache_dir",
        folder: "pnpm-cache",
        clone_at: "",
        reason: "pnpm's metadata cache; offline, the pnpm that switches to the pinned version needs it",
    },
    Row {
        source: Source::PnpmEngine,
        variable: "PNPM_HOME",
        folder: "pnpm-home",
        clone_at: "package-manager-store",
        reason: "pnpm's engine store; offline, the switch to the pinned pnpm needs it, and it keeps `_tmp_*` there",
    },
];

/// A folder in the shared temp folder that a toolchain locks in, and why the run may write it.
#[derive(Debug, Clone, Copy)]
pub struct LockRow {
    /// The folder's name before `-<uid>`.
    pub prefix: &'static str,
    pub reason: &'static str,
}

/// pnpm's two lock folders (`ts-0243-zv`, measured): an install fails without them.
pub const LOCK_ROWS: [LockRow; 2] = [
    LockRow {
        prefix: "pnpm-store-operation-locks",
        reason: "pnpm locks the content store while it writes",
    },
    LockRow {
        prefix: "pnpm-dir-locks",
        reason: "pnpm locks a folder while it installs into it",
    },
];

/// pnpm's lock folders for the user `uid`, as written (`/tmp` is a link on macOS; the plan resolves them).
pub fn lock_folders(uid: u32) -> Vec<PathBuf> {
    LOCK_ROWS
        .iter()
        .map(|row| Path::new("/tmp").join(format!("{}-{uid}", row.prefix)))
        .collect()
}

/// A lock folder of [`lock_folders`] as a real path for the write list. One that is a link is refused: the shared
/// temp folder is anyone's to write, so a link there could name a folder of the person's, and the write list would
/// follow it. One that does not exist yet is the real form of its parent with its name.
pub fn real_lock_folder(folder: &Path) -> Result<PathBuf, String> {
    match fs::symlink_metadata(folder) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(format!(
                "the pnpm lock folder `{}` is a link, so it is not put on the run's write list; delete it, and pnpm \
                 makes the folder again",
                folder.display()
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "the pnpm lock folder `{}`: {error}",
                folder.display()
            ));
        }
    }
    crate::sandbox_plan::real_path(folder)
        .map_err(|error| format!("the pnpm lock folder `{}`: {error}", folder.display()))
}

/// The folder of `board`'s cache under `data_dir`, as written (not made, not resolved). Refused for a board id that is
/// not a safe token, since it names a folder.
pub fn cache_path(data_dir: &Path, board: &str) -> Result<PathBuf, String> {
    if !is_safe_token(board) {
        return Err(format!(
            "the board id `{board}` is not a safe token, so it cannot name a toolchain cache folder"
        ));
    }
    Ok(data_dir.join(CACHES_DIR).join(board))
}

/// The toolchain variables for a cache folder: each of [`ROWS`] and the folder it names.
pub fn environment(cache: &Path) -> Vec<(&'static str, String)> {
    ROWS.iter()
        .map(|row| {
            (
                row.variable,
                cache.join(row.folder).to_string_lossy().into_owned(),
            )
        })
        .collect()
}

/// Where the person's caches are: their home, and the base environment (what their login shell sets).
pub struct PersonCaches<'a> {
    pub home: &'a Path,
    pub env: &'a BTreeMap<String, String>,
}

impl PersonCaches<'_> {
    /// The place `source` is at: the variable that names it when it is set to an absolute path, else the tool's own
    /// default for the platform. A store set in an `.npmrc` is not read (the home's `.npmrc` is a read-deny row).
    pub fn source(&self, source: Source) -> PathBuf {
        match source {
            Source::CargoRegistry => self.cargo_home().join("registry"),
            Source::PnpmStore => self
                .var("pnpm_config_store_dir")
                .unwrap_or_else(|| self.pnpm_home().join("store")),
            Source::PnpmMetadata => self
                .var("pnpm_config_cache_dir")
                .unwrap_or_else(|| self.pnpm_cache_default()),
            Source::PnpmEngine => self.pnpm_home().join("package-manager-store"),
        }
    }

    fn var(&self, name: &str) -> Option<PathBuf> {
        let value = self.env.get(name)?;
        let path = Path::new(value);
        path.is_absolute().then(|| path.to_path_buf())
    }

    fn cargo_home(&self) -> PathBuf {
        self.var("CARGO_HOME")
            .unwrap_or_else(|| self.home.join(".cargo"))
    }

    fn pnpm_home(&self) -> PathBuf {
        if let Some(path) = self.var("PNPM_HOME") {
            return path;
        }
        if cfg!(target_os = "macos") {
            return self.home.join("Library/pnpm");
        }
        self.var("XDG_DATA_HOME")
            .unwrap_or_else(|| self.home.join(".local/share"))
            .join("pnpm")
    }

    fn pnpm_cache_default(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            return self.home.join("Library/Caches/pnpm");
        }
        self.var("XDG_CACHE_HOME")
            .unwrap_or_else(|| self.home.join(".cache"))
            .join("pnpm")
    }
}

/// Makes a copy-on-write clone of a folder. The only way a cache is filled from the person's: no implementation copies
/// file by file, and a refusal leaves the folder to start empty.
pub trait CloneTree {
    /// Clones the folder `from` as the new folder `to`, which does not exist yet. Any error is a refusal.
    fn clone_tree(&self, from: &Path, to: &Path) -> io::Result<()>;
}

/// `clonefile(2)` on macOS (one call clones the whole tree), and a reflink of each file on Linux (`reflink`).
/// Elsewhere every call is refused, so the folder starts empty.
pub struct SystemClone;

impl CloneTree for SystemClone {
    #[cfg(target_os = "macos")]
    fn clone_tree(&self, from: &Path, to: &Path) -> io::Result<()> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let c_path = |path: &Path| {
            CString::new(path.as_os_str().as_bytes()).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "the path holds a NUL byte")
            })
        };
        let (from, to) = (c_path(from)?, c_path(to)?);
        // SAFETY: both are NUL-terminated strings that outlive the call; flags 0 follows a link at `from`, as a
        // dotfiles-managed cache folder may be one.
        let rc = unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) };
        if rc == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(target_os = "linux")]
    fn clone_tree(&self, from: &Path, to: &Path) -> io::Result<()> {
        crate::reflink::clone_tree(from, to)
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fn clone_tree(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this platform has no copy-on-write clone",
        ))
    }
}

/// A helper that refuses every clone, as a volume without clones does: every folder starts empty. The daemon's default
/// ([`crate::daemon::DaemonOptions::new`]), so that no test's daemon reads or clones the person's caches.
pub struct NoClone;

impl CloneTree for NoClone {
    fn clone_tree(&self, _from: &Path, _to: &Path) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "cloning is switched off",
        ))
    }
}

/// The helper for a daemon under the root named by `COLLIDE_DAEMON_ROOT` (`root_env`): the real one only when that
/// is not set, as with the keychain, the published version and the login probe. A daemon under an overridden root is
/// a test's, and its home is a temp folder: it never clones what may be the person's caches.
pub fn clone_for_root(root_env: Option<&str>) -> std::sync::Arc<dyn CloneTree + Send + Sync> {
    match root_env {
        Some(_) => std::sync::Arc::new(NoClone),
        None => std::sync::Arc::new(SystemClone),
    }
}

/// How one folder of a cache started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    Cloned,
    /// Empty, with why: the person has no such cache, or the clone was refused.
    Empty(String),
}

/// A board's cache after [`ensure`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cache {
    /// The cache folder, a real path.
    pub dir: PathBuf,
    /// The folders this call made, each with how it started. Empty when the cache was there already.
    pub made: Vec<(&'static str, Start)>,
}

#[derive(Debug)]
pub enum CacheError {
    /// The volume is under the floor: nothing was made.
    Disk(DiskPause),
    Failed(String),
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CacheError::Disk(pause) => write!(f, "{}", pause.queue_item().title),
            CacheError::Failed(message) => write!(f, "{message}"),
        }
    }
}

/// What a board's cache lacks: its real folder, and each folder of [`ROWS`] that is not there.
struct Located {
    dir: PathBuf,
    missing: Vec<&'static Row>,
}

fn locate(data_dir: &Path, board: &str) -> Result<Located, CacheError> {
    let planned = cache_path(data_dir, board).map_err(CacheError::Failed)?;
    let dir = real_path(&planned)
        .map_err(|error| CacheError::Failed(format!("resolving {}: {error}", planned.display())))?;
    let missing = ROWS
        .iter()
        .filter(|row| !dir.join(row.folder).exists())
        .collect();
    Ok(Located { dir, missing })
}

/// Reads the disk floor on the volume of a cache that is to be made.
fn read_floor(dir: &Path, guard: &DiskGuard) -> Result<(), CacheError> {
    match guard.check(dir, Before::Cache) {
        Ok(()) => Ok(()),
        Err(DiskError::Paused(pause)) => Err(CacheError::Disk(pause)),
        Err(error) => Err(CacheError::Failed(error.to_string())),
    }
}

/// Whether `board`'s cache is yet to be made: some folder of [`ROWS`] is not there. The disk floor is read for a cache
/// that is, so a run that must wait for the clone ([`ensure`]) pauses for disk at once instead. Nothing is made.
pub fn pending(data_dir: &Path, board: &str, guard: &DiskGuard) -> Result<bool, CacheError> {
    let located = locate(data_dir, board)?;
    if located.missing.is_empty() {
        return Ok(false);
    }
    read_floor(&located.dir, guard)?;
    Ok(true)
}

/// The cache of `board`, made when it is not there. Each folder of [`ROWS`] that is missing is made, as a clone of the
/// person's cache when `cloner` takes it, else empty; a folder that is there is left as it is, so nothing is made
/// twice and a run's own additions are never cloned over. The disk guard is read before the first folder is made.
///
/// A clone lands under a temporary name beside its folder ([`MAKING`]) and is renamed into place when it is whole, so
/// a folder that is there was made whole: a stop in the middle of a clone leaves only the temporary folder, which the
/// next call deletes by its exact path before it clones again. It takes minutes for a big cache: call it off the
/// request path, and never twice at once for one board.
pub fn ensure(
    data_dir: &Path,
    board: &str,
    person: &PersonCaches,
    cloner: &dyn CloneTree,
    guard: &DiskGuard,
) -> Result<Cache, CacheError> {
    let failed = |what: String, error: io::Error| CacheError::Failed(format!("{what}: {error}"));
    let Located { dir, missing } = locate(data_dir, board)?;
    let mut made = Vec::new();
    if !missing.is_empty() {
        read_floor(&dir, guard)?;
        make_folder(&dir).map_err(|error| failed(format!("making {}", dir.display()), error))?;
    }
    for row in missing {
        let start = start_folder(&dir, row, &person.source(row.source), cloner)
            .map_err(|error| failed(format!("making {}", dir.join(row.folder).display()), error))?;
        made.push((row.folder, start));
    }
    Ok(Cache { dir, made })
}

/// The end of the name a folder's clone has until it is whole: `pnpm-store.making`.
const MAKING: &str = ".making";

/// Makes one folder of the cache, as a clone of `source` when there is one and `cloner` takes it.
fn start_folder(dir: &Path, row: &Row, source: &Path, cloner: &dyn CloneTree) -> io::Result<Start> {
    let folder = dir.join(row.folder);
    let making = dir.join(format!("{}{MAKING}", row.folder));
    // What a stop left of an earlier clone is not a cache: it is deleted by its exact path, so the clone starts clean.
    delete_folder(&making)?;
    if !source.is_dir() {
        make_folder(&folder)?;
        return Ok(Start::Empty(format!("there is no {}", source.display())));
    }
    let target = if row.clone_at.is_empty() {
        making.clone()
    } else {
        make_folder(&making)?;
        making.join(row.clone_at)
    };
    match cloner.clone_tree(source, &target) {
        Ok(()) => {
            crate::os::fs::rename(&making, &folder)?;
            Ok(Start::Cloned)
        }
        Err(error) => {
            // A refusal may leave part of a folder; the folder starts empty.
            delete_folder(&making)?;
            make_folder(&folder)?;
            Ok(Start::Empty(format!(
                "cloning {} was refused: {error}",
                source.display()
            )))
        }
    }
}

/// Deletes the folder `path`, by its exact path. A folder that is not there is not an error.
fn delete_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A folder only the person can enter, with its parents.
fn make_folder(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
}

/// The folder beside the boards' caches that a cache is moved into to be deleted. A board id cannot start with a dot.
const CLEARING: &str = ".clearing";

/// Deletes the cache of `board` (board removal and `workspace.clear`). `Ok(false)` when there was none. It is moved
/// aside first, so a delete that fails or is cut short leaves no part of a folder that [`ensure`] would take as whole.
/// What is left aside is deleted by [`sweep`].
pub fn remove(data_dir: &Path, board: &str) -> Result<bool, String> {
    let path = cache_path(data_dir, board)?;
    let failed = |error: io::Error| format!("deleting {}: {error}", path.display());
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // An earlier delete may have left its folder aside. It is not this call's to report.
            let _ = sweep(data_dir);
            return Ok(false);
        }
        Err(error) => return Err(failed(error)),
        Ok(_) => {}
    }
    let clearing = data_dir.join(CACHES_DIR).join(CLEARING);
    make_folder(&clearing).map_err(failed)?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let aside = clearing.join(format!("{board}-{nanos}"));
    crate::os::fs::rename(&path, &aside).map_err(failed)?;
    match sweep(data_dir) {
        Err(message) if fs::symlink_metadata(&aside).is_ok() => Err(format!(
            "{message}. The cache is out of use, and Collide tries again at the next clear or start"
        )),
        _ => Ok(true),
    }
}

/// Deletes every cache that was moved aside to be deleted. One sweep runs at a time. The first failure is returned
/// after the others are tried.
pub fn sweep(data_dir: &Path) -> Result<(), String> {
    static SWEEPING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _sweeping = SWEEPING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let clearing = data_dir.join(CACHES_DIR).join(CLEARING);
    let failed = |path: &Path, error: io::Error| format!("deleting {}: {error}", path.display());
    let entries = match fs::read_dir(&clearing) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(failed(&clearing, error)),
    };
    let mut first = Ok(());
    for entry in entries {
        let deleted = match entry {
            Ok(entry) => {
                let path = entry.path();
                delete_folder(&path).map_err(|error| failed(&path, error))
            }
            Err(error) => Err(failed(&clearing, error)),
        };
        first = first.and(deleted);
    }
    first
}

/// Allocated disk usage and timestamp for one toolchain subfolder (`cargo`, `pnpm-store`, etc.; ts-0334-qs).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ToolchainEntryStats {
    pub folder: String,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_ms: Option<u64>,
}

/// Disk-usage summary of one board's private toolchain cache (`<data>/toolchains/<board>/`; ts-0334-qs).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BoardCacheStats {
    pub board: String,
    pub dir: PathBuf,
    pub total_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified_ms: Option<u64>,
    pub entries: Vec<ToolchainEntryStats>,
}

fn dir_modified_ms(path: &Path) -> Option<u64> {
    let meta = fs::metadata(path).ok()?;
    let mtime = meta.modified().ok()?;
    let dur = mtime.duration_since(std::time::UNIX_EPOCH).ok()?;
    u64::try_from(dur.as_millis()).ok()
}

/// Measures allocated bytes and modification timestamps for `board`'s private toolchain cache (ts-0334-qs),
/// including any opt-in ecosystem cache folders under the board directory (ts-0623-ec r1-A-2).
pub fn inspect(data_dir: &Path, board: &str) -> Result<BoardCacheStats, String> {
    let dir = cache_path(data_dir, board)?;
    let mut folder_names: Vec<String> = ROWS.iter().map(|row| row.folder.to_string()).collect();
    if let Ok(read) = fs::read_dir(&dir) {
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') && !folder_names.contains(&name) {
                folder_names.push(name);
            }
        }
    }
    let mut entries = Vec::with_capacity(folder_names.len());
    let mut total_bytes = 0u64;
    let mut last_modified_ms: Option<u64> = None;

    for folder in folder_names {
        let folder_path = dir.join(&folder);
        let (bytes, modified_ms) = if folder_path.exists() {
            let bytes = crate::workspace::disk_use(&folder_path)
                .map_err(|e| format!("measuring {}: {e}", folder_path.display()))?;
            (bytes, dir_modified_ms(&folder_path))
        } else {
            (0, None)
        };
        total_bytes = total_bytes.saturating_add(bytes);
        if let Some(ms) = modified_ms {
            last_modified_ms = Some(last_modified_ms.map_or(ms, |prev| prev.max(ms)));
        }
        entries.push(ToolchainEntryStats {
            folder,
            bytes,
            modified_ms,
        });
    }

    Ok(BoardCacheStats {
        board: board.to_string(),
        dir,
        total_bytes,
        last_modified_ms,
        entries,
    })
}

/// Atomically refreshes `board`'s toolchain cache from the person's host caches (ts-0334-qs):
/// refuses while a run on `board` is active, checks the disk floor, clones into `<board>.refreshing`, swaps it
/// into place, and deletes the old copy.
pub fn refresh(
    data_dir: &Path,
    board: &str,
    board_has_live_run: bool,
    person: &PersonCaches,
    cloner: &dyn CloneTree,
    guard: &DiskGuard,
) -> Result<Cache, CacheError> {
    if board_has_live_run {
        return Err(CacheError::Failed(format!(
            "cannot refresh toolchain cache for board `{board}` while a run is active"
        )));
    }
    let failed = |what: String, error: io::Error| CacheError::Failed(format!("{what}: {error}"));
    let planned = cache_path(data_dir, board).map_err(CacheError::Failed)?;
    let dir = real_path(&planned)
        .map_err(|error| CacheError::Failed(format!("resolving {}: {error}", planned.display())))?;
    let parent = dir
        .parent()
        .ok_or_else(|| CacheError::Failed(format!("{} has no parent directory", dir.display())))?;
    make_folder(parent).map_err(|error| failed(format!("making {}", parent.display()), error))?;
    read_floor(parent, guard)?;

    let staging = parent.join(format!("{board}.refreshing"));
    let old = parent.join(format!("{board}.old"));
    delete_folder(&staging).map_err(|e| failed(format!("cleaning {}", staging.display()), e))?;
    delete_folder(&old).map_err(|e| failed(format!("cleaning {}", old.display()), e))?;
    make_folder(&staging).map_err(|e| failed(format!("making {}", staging.display()), e))?;

    let mut made = Vec::with_capacity(ROWS.len());
    for row in ROWS {
        match start_folder(&staging, &row, &person.source(row.source), cloner) {
            Ok(start) => made.push((row.folder, start)),
            Err(error) => {
                let _ = delete_folder(&staging);
                return Err(failed(
                    format!("refreshing {}", staging.join(row.folder).display()),
                    error,
                ));
            }
        }
    }

    let had_existing = dir.exists();
    if had_existing {
        crate::os::fs::rename(&dir, &old).map_err(|e| {
            let _ = delete_folder(&staging);
            failed(format!("moving old cache {}", dir.display()), e)
        })?;
    }
    if let Err(error) = crate::os::fs::rename(&staging, &dir) {
        if had_existing {
            let _ = crate::os::fs::rename(&old, &dir);
        }
        let _ = delete_folder(&staging);
        return Err(failed(
            format!("installing refreshed cache {}", dir.display()),
            error,
        ));
    }
    let _ = delete_folder(&old);

    Ok(Cache { dir, made })
}

/// Clears `board`'s private toolchain cache (ts-0334-qs), refusing while a run on `board` is active.
pub fn clear(data_dir: &Path, board: &str, board_has_live_run: bool) -> Result<bool, String> {
    if board_has_live_run {
        return Err(format!(
            "cannot clear toolchain cache for board `{board}` while a run is active"
        ));
    }
    remove(data_dir, board)
}

#[cfg(test)]
mod hygiene_tests {
    use super::*;
    use crate::disk::{Floor, FreeSpace};
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "collide-cache-hygiene-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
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

    /// Test cloner that copies a single marker file so cross-platform tests verify swap semantics.
    struct CopyMarkerClone;
    impl CloneTree for CopyMarkerClone {
        fn clone_tree(&self, from: &Path, to: &Path) -> io::Result<()> {
            fs::create_dir_all(to)?;
            if let Ok(text) = fs::read_to_string(from.join("marker.txt")) {
                fs::write(to.join("marker.txt"), text)?;
            }
            Ok(())
        }
    }

    #[test]
    fn inspect_atomic_refresh_active_run_refusal_and_clear() {
        let tmp = TempDir::new();
        let data_dir = tmp.0.join("data");
        let home = tmp.0.join("home");
        let cargo_reg = home.join(".cargo/registry");
        fs::create_dir_all(&cargo_reg).unwrap();
        fs::write(cargo_reg.join("marker.txt"), "v1-registry-data").unwrap();

        let env = BTreeMap::new();
        let person = PersonCaches {
            home: &home,
            env: &env,
        };
        let plenty = FixedFree(50 * 1024 * 1024 * 1024);
        let low = FixedFree(1024);
        let guard_ok = DiskGuard::new(&plenty, Floor::default());
        let guard_low = DiskGuard::new(&low, Floor::default());

        let initial = ensure(&data_dir, "b-1", &person, &CopyMarkerClone, &guard_ok).unwrap();
        assert_eq!(
            fs::read_to_string(initial.dir.join("cargo/registry/marker.txt")).unwrap(),
            "v1-registry-data"
        );

        let stats = inspect(&data_dir, "b-1").unwrap();
        assert_eq!(stats.entries.len(), ROWS.len());
        assert!(stats.total_bytes > 0);
        assert!(stats.last_modified_ms.is_some());

        // Active run refuses refresh and clear.
        assert!(matches!(
            refresh(&data_dir, "b-1", true, &person, &CopyMarkerClone, &guard_ok),
            Err(CacheError::Failed(msg)) if msg.contains("active")
        ));
        assert!(
            clear(&data_dir, "b-1", true)
                .unwrap_err()
                .contains("active")
        );

        // Low disk refuses refresh before replacing the existing cache.
        assert!(matches!(
            refresh(
                &data_dir,
                "b-1",
                false,
                &person,
                &CopyMarkerClone,
                &guard_low
            ),
            Err(CacheError::Disk(_))
        ));

        // Update host cache and refresh atomically.
        fs::write(cargo_reg.join("marker.txt"), "v2-fresh-registry").unwrap();
        let refreshed = refresh(
            &data_dir,
            "b-1",
            false,
            &person,
            &CopyMarkerClone,
            &guard_ok,
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(refreshed.dir.join("cargo/registry/marker.txt")).unwrap(),
            "v2-fresh-registry"
        );

        // Clear removes the cache cleanly.
        assert!(clear(&data_dir, "b-1", false).unwrap());
        let after_clear = inspect(&data_dir, "b-1").unwrap();
        assert_eq!(after_clear.total_bytes, 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_delete_that_fails_leaves_no_part_of_a_cache_and_is_finished_later() {
        use std::os::unix::fs::PermissionsExt;
        let data = TempDir::new();
        let cache = data.0.join(CACHES_DIR).join("b-1");
        for row in ROWS {
            fs::create_dir_all(cache.join(row.folder)).unwrap();
        }
        let locked = cache.join("cargo/locked");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("entry"), "x").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

        let message = clear(&data.0, "b-1", false).unwrap_err();
        assert!(message.contains("deleting"), "{message}");
        assert!(!cache.exists(), "nothing is left where a run would use it");

        let clearing = data.0.join(CACHES_DIR).join(CLEARING);
        let left = fs::read_dir(&clearing).unwrap().next().unwrap().unwrap();
        let locked = left.path().join("cargo/locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(clear(&data.0, "b-1", false), Ok(false));
        assert_eq!(fs::read_dir(&clearing).unwrap().count(), 0);
    }
}
