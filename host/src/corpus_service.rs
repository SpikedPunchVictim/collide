//! The corpus of a board in the daemon (ts-0116-wh; 0.10, Identity, Protocol and Ref-scoped sources). One service
//! for each board holds a [`Corpus`] ([`collide_core::corpus`]), fills it from the board's sources, keeps it in step
//! with their notifications, and keeps a copy of it in the store ([`crate::corpus_store`]) for the next start.
//!
//! **Start.** A board's service starts when the daemon does (for each board the store holds), and at the first
//! `task.list` or `task.get` of a board that was opened since. Its own thread does the work, so no start waits for a
//! provider. It declares each source of the board's line that may start (an untrusted line starts none: the sources
//! refuse), builds the corpus the cache held and serves it with `refreshing` set, lists every source for every
//! checkout, and records what differs as `task.changed` with the cause `startup`, `task.removed` and `task.invalid`
//! ([`reconcile_by_source`]). Then it replaces the cache, serves the fresh corpus, and tells each source that has
//! `watch` which checkouts to watch.
//!
//! **Checkouts.** The entries of `git worktree list` that pass the board's `checkout_filter`: the board's root, the
//! worktrees below the daemon's workspaces folder, and any other. The set is read again every `recheck` (10 s). A
//! change to it relists each ref-scoped source and tells the watching ones the new set.
//!
//! **Notifications.** One pump thread for each provider that has `watch` applies each notification to the corpus and
//! to the cache and records its event, with the source. A write that went through `task.apply` is noted first
//! ([`BoardCorpus::note_write`]) with its (key, checkout, version), and the notification of the same triple is
//! dropped, so a write is one event, with the actor of the connection that made it. So is one that moves
//! a task to the state and version the corpus already holds: the same move told twice, or found by a listing first.
//! `task.collision` is a hint to list the source again, since collisions come from the lists. `source.stale`, a
//! provider that cannot be reached and a list that fails mark the source stale: its last tasks stay listed, and the
//! next recheck lists it again.
//!
//! **Every `recheck`.** A source with no `watch` is listed again. So is one whose provider was started again (the
//! supervisor restarted it, or a setting changed and the daemon stopped it), after the watch is told once more, and
//! one that is stale. A source that did not start is tried again after a longer wait each time.
//!
//! **One lock order.** The gate is taken before the state, never the other way: a write holds the gate across its
//! `apply`, its event and [`BoardCorpus::note_write`], and a listing holds it across the lists and what it applies,
//! so a list that began before a write cannot undo it. `task.list` and `task.get` read the state alone.
//!
//! **What is not here.** Views, `task.sections`, experiment branches and the adopted-worktree reading are other
//! items'. The scratch source is listed live and never cached: only the daemon writes it.

use crate::boards;
use crate::config_get::BoardRef;
use crate::corpus_store::CorpusCache;
use crate::leaving::Leaving;
use crate::scratch;
use crate::sources::{REDECLARE_LIMIT, REDECLARE_WINDOW, Redeclared, Source, SourceError, Sources};
use crate::store::Store;
use crate::supervisor::SupervisedProvider;
use crate::write_guard::canonical;
use collide_core::change::Effect;
use collide_core::corpus::{
    CheckoutInfo, CheckoutKind, Corpus, ListFilter, Page, reconcile_by_source,
};
use collide_core::events::EventBody;
use collide_core::owner::task::{NotStartedSource, TaskListResult};
use collide_core::provider::{
    ChangeCause, CollectionsChanged, GetParams, InitializeResult, ListParams, ListResult,
    ProviderEvent, Scope, SourceStale, StaleCause, Task, TaskChanged, WatchParams,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often a thread looks at the stop flag while it waits.
const SLICE: Duration = Duration::from_millis(50);

/// How many (key, checkout, version) of writes are kept to drop the notifications of the same writes.
const WRITTEN_KEPT: usize = 256;

/// The most a source that did not start waits before it is tried again, in `recheck` intervals.
const BACKOFF_CAP: u32 = 64;

/// How many `recheck` intervals a board whose folder is gone waits between two looks (10 min at 10 s). A look that
/// finds the folder again is also the one that says so, so the board is read again within this wait.
pub const GONE_PERIODS: u32 = 60;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

fn short_of(key: &str) -> &str {
    key.split_once(':').map_or(key, |(_, short)| short)
}

fn without_body(task: Task) -> Task {
    Task { body: None, ..task }
}

/// What the daemon is told when the checks with a Queue item change: the board, the ids of the items added and those
/// removed (see [`source_check_id`] and [`status_check_id`]).
pub type ChecksChanged = Arc<dyn Fn(&str, &[String], &[String]) + Send + Sync>;

/// What the services of all boards are made of.
pub struct CorporaConfig {
    pub sources: Arc<Sources>,
    pub store: Arc<Store>,
    /// Added to the environment of every git command, as the daemon's other git is ([`crate::daemon::DaemonOptions`]).
    pub git_env: Vec<(String, String)>,
    /// The folder the daemon's workspaces are made in: a worktree below it is a workspace of the board.
    pub workspaces_dir: PathBuf,
    /// The `PATH` the tools a pack needs are found on, read at each use.
    pub tools: Arc<dyn Fn() -> OsString + Send + Sync>,
    /// Records an event with the daemon as its actor.
    pub record: Arc<dyn Fn(EventBody) + Send + Sync>,
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
    /// Whether the daemon is stopping.
    pub stopping: Arc<dyn Fn() -> bool + Send + Sync>,
    /// How often the checkout set and the sources that need it are looked at again (10 s).
    pub recheck: Duration,
    /// The worktrees Collide itself removes: a source that cannot read one of them has not failed.
    pub leaving: Arc<Leaving>,
    /// The wall clock in ms, for when a source was first seen unable to check ([`SourceCheck::since_ms`]).
    pub now_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// Told of the checks of a board that came to have a Queue item and those that stopped having one, as the service
    /// last reported them: the board, the ids of the items added and of those removed. Never called with a lock of the
    /// service held, and never with both lists empty (ts-0171-ds, ts-0299-uk).
    pub checks_changed: ChecksChanged,
}

/// The services of every board the daemon has been asked about.
pub struct Corpora {
    config: Arc<CorporaConfig>,
    boards: Mutex<BTreeMap<String, Arc<BoardCorpus>>>,
    closed: AtomicBool,
}

impl Corpora {
    pub fn new(config: CorporaConfig) -> Corpora {
        Corpora {
            config: Arc::new(config),
            boards: Mutex::new(BTreeMap::new()),
            closed: AtomicBool::new(false),
        }
    }

    /// The service of `board`, started if it is not. `None` once the daemon is stopping.
    pub fn ensure(&self, board: &str, root: &Path) -> Option<Arc<BoardCorpus>> {
        if self.closed.load(Ordering::SeqCst) {
            return None;
        }
        let mut boards = locked(&self.boards);
        if let Some(found) = boards.get(board) {
            return Some(found.clone());
        }
        let service = BoardCorpus::start(self.config.clone(), board, root);
        boards.insert(board.to_string(), service.clone());
        Some(service)
    }

    /// Ends the service of `board` and starts another from `root`, for a board that was located (ts-0191-nv): a
    /// service reads its board's folder, so one that began at the old root is of no use at the new one. The caller has
    /// stopped the board's providers, so no call the old service waits on can hold it up. `None` once the daemon is
    /// stopping.
    pub fn restart(&self, board: &str, root: &Path) -> Option<Arc<BoardCorpus>> {
        let old = locked(&self.boards).remove(board);
        if let Some(old) = old {
            old.close();
        }
        self.ensure(board, root)
    }

    /// Ends the service of `board` and forgets its cache, for a board that was removed (ts-0222-gx). The caller has
    /// stopped the board's providers. The service is closed first, so it cannot write rows after they are dropped.
    /// Opening the folder again starts a service that reads the board afresh.
    pub fn remove(&self, board: &str) -> Result<(), crate::store::StoreError> {
        let old = locked(&self.boards).remove(board);
        if let Some(old) = old {
            old.close();
        }
        self.config.store.corpus_drop_board(board)
    }

    /// The service of `board` if one has started.
    pub fn get(&self, board: &str) -> Option<Arc<BoardCorpus>> {
        locked(&self.boards).get(board).cloned()
    }

    /// Every service that has started, with its board's id, in id order.
    pub fn started(&self) -> Vec<(String, Arc<BoardCorpus>)> {
        locked(&self.boards)
            .iter()
            .map(|(board, service)| (board.clone(), service.clone()))
            .collect()
    }

    /// Starts the service of every board the store holds. Each does its work on its own thread.
    pub fn start_stored(&self) {
        match self.config.store.boards() {
            Ok(boards) => {
                for board in boards {
                    self.ensure(&board.id, Path::new(&board.root));
                }
            }
            Err(error) => (self.config.log)(&format!(
                "the boards could not be read to start their corpus: {error}"
            )),
        }
    }

    /// Ends every service and joins its threads. The daemon stops its sources first, so a call that is waiting on a
    /// provider returns.
    pub fn shutdown(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let boards = std::mem::take(&mut *locked(&self.boards));
        for service in boards.into_values() {
            service.join();
        }
    }
}

// ---- one board ----------------------------------------------------------------------------------------------------

/// What the service knows of one source it brought up.
struct Run {
    /// Which start of the provider this was ([`Source::instance`]).
    instance: u64,
    watch: bool,
    scope: Scope,
    /// The checkouts the source was last told to watch.
    told: Option<Vec<String>>,
    /// The source's last list or notification said it is stale: the whole source when `whole`, else these checkouts.
    stale: Option<StaleAt>,
}

#[derive(Default)]
struct StaleAt {
    whole: bool,
    checkouts: BTreeSet<String>,
}

struct Failing {
    times: u32,
    next: Instant,
    reason: String,
    /// The state refused the start (a pack that is not trusted, a line that does not load), which is the person's to
    /// settle in its own place and not a check that could not finish.
    refused: bool,
}

/// A source that could not check, as the Queue says it: one item while the source is stale and its notice was not
/// `quiet` (ts-0171-ds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCheck {
    pub source: String,
    pub reason: String,
    pub cause: Option<StaleCause>,
    /// When this service first saw the source unable to check, in ms of the wall clock.
    pub since_ms: u64,
}

/// The id of the Queue item of a source that could not check: derived from the board and the source, so it is the
/// same each time it is listed and for as long as the source stays so (ts-0171-ds).
pub fn source_check_id(board: &str, source: &str) -> String {
    format!("source-check:{board}:{source}")
}

/// The id of the Queue item of a status no one mapped: derived from the board, the source and the status (ts-0299-uk).
pub fn status_check_id(board: &str, source: &str, status: &str) -> String {
    format!("status-check:{board}:{source}:{status}")
}

/// A status a source declared `unmapped` and the board's `status_mapping` does not map, as the Queue says it: one item
/// while the source declares it (ts-0299-uk).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusCheck {
    pub source: String,
    pub status: String,
    /// When this service first saw the source declare the status unmapped, in ms of the wall clock.
    pub since_ms: u64,
}

/// A source's own `source.stale` notice: the mark it makes (with the provider's reason, cause and quiet flag) and what
/// the source's run remembers of it. A mark made by a failed call stays until a list succeeds, so a notice that came
/// before the failure is applied first, to be the first mark.
fn apply_stale(state: &mut State, name: &str, stale: SourceStale) {
    let _ = state.corpus.mark_stale_notified(name, &stale);
    let checkout = stale.checkout;
    if let Some(run) = state.runs.get_mut(name) {
        let stale = run.stale.get_or_insert_with(StaleAt::default);
        match checkout {
            Some(checkout) => {
                stale.checkouts.insert(checkout);
            }
            None => stale.whole = true,
        }
    }
}

#[derive(Default)]
struct State {
    corpus: Corpus,
    /// The first listing has not ended: the corpus is the cached one, or empty.
    refreshing: bool,
    checkouts: Vec<CheckoutInfo>,
    runs: BTreeMap<String, Run>,
    /// (key, checkout, version) of the writes made through `task.apply`, oldest first.
    written: VecDeque<(String, Option<String>, String)>,
    /// Sources that did not start: how many times in a row, when they are tried again, and why the last try failed.
    failing: BTreeMap<String, Failing>,
    /// Sources to list again at the next look, for a `task.collision` hint.
    wanted: BTreeSet<String>,
    /// Why the last look could not read the board's line or list its checkouts, so its sources are not known. A look
    /// that reads both clears it.
    unread: Option<String>,
    /// The pack that provides each source of the board's line, as the last look read the line. Scratch has none.
    packs: BTreeMap<String, String>,
    /// Sources whose item the person dismissed, until the source is fresh. Kept in memory: a restart lists them again.
    dismissed: BTreeSet<String>,
    /// When each source that cannot check was first seen so, until it is fresh.
    check_since: BTreeMap<String, u64>,
    /// The statuses (source, status) whose item the person dismissed, until the source stops declaring them unmapped.
    dismissed_statuses: BTreeSet<(String, String)>,
    /// When each (source, status) was first seen unmapped.
    status_since: BTreeMap<(String, String), u64>,
    /// The ids of the items, as `checks_changed` was last told.
    reported: BTreeSet<String>,
}

struct Inner {
    config: Arc<CorporaConfig>,
    board: String,
    root: PathBuf,
    state: Mutex<State>,
    gate: Mutex<()>,
    /// Held by the start and by each look, so a retry and the thread's own look never list a source at once.
    looking: Mutex<()>,
    /// Held while the sources with an item are compared with the last report and `checks_changed` is called, so the
    /// reports of one board come in the order of the changes.
    reporting: Mutex<()>,
    nudged: AtomicBool,
    /// This service was ended on its own ([`Corpora::restart`]), apart from the daemon stopping.
    closed: AtomicBool,
    handles: Mutex<Vec<JoinHandle<()>>>,
    /// What the cache held when the service started, for the first listing's comparison.
    cache: Mutex<Option<CorpusCache>>,
}

/// The service of one board. See the module doc.
pub struct BoardCorpus {
    inner: Arc<Inner>,
}

impl BoardCorpus {
    fn start(config: Arc<CorporaConfig>, board: &str, root: &Path) -> Arc<BoardCorpus> {
        let inner = Arc::new(Inner {
            config,
            board: board.to_string(),
            root: root.to_path_buf(),
            state: Mutex::new(State {
                refreshing: true,
                ..State::default()
            }),
            gate: Mutex::new(()),
            looking: Mutex::new(()),
            reporting: Mutex::new(()),
            nudged: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            handles: Mutex::new(Vec::new()),
            cache: Mutex::new(None),
        });
        inner.serve_cache();
        let running = inner.clone();
        let spawned = std::thread::Builder::new()
            .name("collide-corpus".to_string())
            .spawn(move || running.run());
        match spawned {
            Ok(handle) => locked(&inner.handles).push(handle),
            Err(error) => {
                (inner.config.log)(&format!("the corpus of {board} could not start: {error}"));
                locked(&inner.state).refreshing = false;
            }
        }
        Arc::new(BoardCorpus { inner })
    }

    /// `task.list`: the corpus through `filter`, one page. `refreshing` says the first listing is still running.
    pub fn list(&self, filter: &ListFilter<'_>, page: &Page<'_>) -> TaskListResult {
        let state = locked(&self.inner.state);
        let mut result = state.corpus.list(filter, page);
        result.refreshing = state.refreshing;
        if page.cursor.is_none() {
            // A source that failed after it declared is in `stale_sources` already, with the tasks it last listed.
            let stale: Vec<&str> = result
                .stale_sources
                .iter()
                .map(|stale| stale.source.as_str())
                .collect();
            result.not_started = state
                .failing
                .iter()
                .filter(|(name, _)| !stale.contains(&name.as_str()))
                .map(|(name, failing)| NotStartedSource {
                    source: name.clone(),
                    reason: failing.reason.clone(),
                })
                .collect();
            result.sources_started = state
                .runs
                .keys()
                .filter(|name| name.as_str() != scratch::SOURCE)
                .count() as u32;
            result.sources_unread = state.unread.clone();
            // A source that never started has declared nothing this run (`not_started`), so its columns are not shown.
            result.sources.retain(|source| {
                !result
                    .not_started
                    .iter()
                    .any(|not| not.source == source.name)
            });
            for source in &mut result.sources {
                source.pack = state.packs.get(&source.name).cloned();
            }
        }
        result
    }

    /// The pack that provides each source of the board's line, as the last look read it. Scratch has none, and a line
    /// that could not be read gives none.
    pub fn packs(&self) -> BTreeMap<String, String> {
        locked(&self.inner.state).packs.clone()
    }

    /// Reads the corpus.
    pub fn read<R>(&self, read: impl FnOnce(&Corpus) -> R) -> R {
        read(&locked(&self.inner.state).corpus)
    }

    /// Whether the first listing has ended.
    pub fn refreshing(&self) -> bool {
        locked(&self.inner.state).refreshing
    }

    /// Why the last look could not read the board's line or its checkouts. `None` when it read both.
    pub fn sources_unread(&self) -> Option<String> {
        locked(&self.inner.state).unread.clone()
    }

    /// The GitHub repository the board's `origin` named when a source of it was last asked for ([`Sources`]'s own
    /// read, so no `git` runs). `None` when it is not on GitHub, or nothing has asked yet.
    pub fn github_origin(&self) -> Option<String> {
        self.inner.config.sources.github_origin(&self.inner.board)
    }

    /// The sources that could not check and have no dismissed item, oldest first: what the Queue lists (ts-0171-ds).
    /// A `quiet` notice raises none, nor does a start the state refused. A source that did not start has the cause
    /// `other`; a source that declared and then failed has the cause of its notice, or none.
    pub fn source_checks(&self) -> Vec<SourceCheck> {
        self.inner.source_checks()
    }

    /// Hides the item of `source` until the source is fresh and stale again.
    pub fn dismiss_source_check(&self, source: &str) {
        locked(&self.inner.state)
            .dismissed
            .insert(source.to_string());
        self.inner.report_checks();
    }

    /// The statuses a source declares unmapped and the person has not dismissed, oldest first, in the order each
    /// source declared them: what the Queue lists as status checks (ts-0299-uk).
    pub fn status_checks(&self) -> Vec<StatusCheck> {
        self.inner.status_checks()
    }

    /// Hides the item of `status` of `source` until the source stops declaring it unmapped.
    pub fn dismiss_status_check(&self, source: &str, status: &str) {
        locked(&self.inner.state)
            .dismissed_statuses
            .insert((source.to_string(), status.to_string()));
        self.inner.report_checks();
    }

    /// Looks at `source` now: lists it again, or starts it again if it did not start, without the wait its failures
    /// earned. A list that succeeds makes it fresh. The other sources are not looked at.
    pub fn retry_source(&self, source: &str) {
        self.inner.look_of(Some(source));
    }

    /// What the write path holds across a source's `apply`, its event and [`BoardCorpus::note_write`].
    pub fn gate(&self) -> MutexGuard<'_, ()> {
        locked(&self.inner.gate)
    }

    /// Looks at the sources now and not at the next recheck: the line was trusted, for one. A source that did not
    /// start is tried at once as well, not after the wait its failures earned, which a trust may have ended.
    pub fn wake(&self) {
        let now = Instant::now();
        for failing in locked(&self.inner.state).failing.values_mut() {
            failing.next = now;
        }
        self.inner.nudged.store(true, Ordering::SeqCst);
    }

    /// A write went through: puts the written task in the corpus and the cache, and remembers what the watcher will
    /// say of it so that its notification is dropped. The caller holds [`BoardCorpus::gate`]. Another item the write
    /// changed is updated from its effect when the corpus holds it; the watcher's notice of one it does not hold is
    /// not dropped. `files` are the ones the write names: an invalid item at one of them is dropped, since a file
    /// that was written is valid or gone. `written_in` is the checkout the write named, `None` for the board's root:
    /// a ref-scoped source that names no checkout on its answer has the written copy held there, where its list
    /// holds the others.
    pub fn note_write(
        &self,
        source: &str,
        task: &Task,
        items: &[Effect],
        files: &[String],
        written_in: Option<&str>,
    ) {
        self.inner
            .note_write(source, task, items, files, written_in);
    }

    /// Ends this service alone, whatever the daemon is doing, and joins its threads.
    fn close(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        self.join();
    }

    fn join(&self) {
        let handles = std::mem::take(&mut *locked(&self.inner.handles));
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl Inner {
    fn stopping(&self) -> bool {
        self.closed.load(Ordering::SeqCst) || (self.config.stopping)()
    }

    fn log(&self, text: &str) {
        (self.config.log)(&format!("corpus of {}: {text}", self.board));
    }

    /// Says that `name` could not be listed, unless the daemon is stopping. The daemon ends the providers of the
    /// sources first, so a list that finds its source ended, or stops at its next page, is not a failure of the source.
    fn log_list_failure(&self, name: &str, why: &str) {
        if !self.stopping() {
            self.log(&format!("{name} could not be listed: {why}"));
        }
    }

    /// Notes why the board's sources could not be read at this look. `line` is logged when the reason is not the one
    /// the last look gave: a board that stays unread says so once. A folder that is gone fails in different steps
    /// (the line, then git), so it is one reason whichever step the look failed in.
    fn note_unread(&self, reason: String, line: &str) {
        let reason = if self.root.is_dir() {
            reason
        } else {
            format!(
                "`{}` is not a folder: it is gone or was moved",
                self.root.display()
            )
        };
        let before = locked(&self.state).unread.replace(reason.clone());
        if before.as_deref() != Some(reason.as_str()) {
            self.log(line);
        }
    }

    /// Notes that this look read the board's line and checkouts, and says so when the last look did not.
    fn note_read(&self) {
        if locked(&self.state).unread.take().is_some() {
            self.log("its sources are read again");
        }
    }

    fn board_ref(&self) -> BoardRef<'_> {
        BoardRef {
            id: &self.board,
            root: &self.root,
        }
    }

    fn source(&self, name: &str) -> Result<Source, SourceError> {
        self.config
            .sources
            .source(self.board_ref(), name, &(self.config.tools)())
    }

    // ---- the thread --------------------------------------------------------------------------------------------

    fn run(self: Arc<Self>) {
        self.startup();
        while !self.stopping() {
            self.wait_for_next_look();
            if self.stopping() {
                break;
            }
            self.look();
        }
    }

    /// How long to wait for the next look: `recheck`, or [`GONE_PERIODS`] of it while the board's folder is gone. A
    /// board that is unread for another reason (a line being edited) is looked at as often as any other.
    fn period(&self) -> Duration {
        if locked(&self.state).unread.is_some() && !self.root.exists() {
            self.config.recheck.saturating_mul(GONE_PERIODS)
        } else {
            self.config.recheck
        }
    }

    fn wait_for_next_look(&self) {
        let until = Instant::now() + self.period();
        while Instant::now() < until && !self.stopping() {
            if self.nudged.swap(false, Ordering::SeqCst) {
                return;
            }
            if !locked(&self.state).wanted.is_empty() {
                return;
            }
            std::thread::sleep(SLICE.min(self.config.recheck));
        }
    }

    // ---- the checkouts ----------------------------------------------------------------------------------------

    /// The board's checkouts now, from git, with the board's `checkout_filter` applied. `Err` says why not.
    fn discover(&self, exclude: &[String]) -> Result<Vec<CheckoutInfo>, String> {
        let listed = boards::worktrees(&self.root, &self.config.git_env)?;
        let root = crate::os::fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        let workspaces = crate::os::fs::canonicalize(&self.config.workspaces_dir)
            .unwrap_or_else(|_| self.config.workspaces_dir.clone());
        let mut found = Vec::new();
        for worktree in listed {
            let path = worktree.path.display().to_string();
            if self.config.leaving.has(&path) {
                continue;
            }
            let kind = if worktree.path == root {
                CheckoutKind::Line { default: true }
            } else if boards::checkout_excluded(exclude, &worktree) {
                continue;
            } else if worktree.path.starts_with(&workspaces) {
                CheckoutKind::Workspace {
                    forked_from: root.display().to_string(),
                }
            } else {
                CheckoutKind::Other
            };
            found.push(CheckoutInfo {
                path,
                kind,
                branch: worktree.branch,
            });
        }
        Ok(found)
    }

    fn targets(&self, scope: Scope, checkouts: &[CheckoutInfo]) -> Vec<Option<String>> {
        match scope {
            Scope::Global => vec![None],
            Scope::Ref => checkouts
                .iter()
                .map(|checkout| Some(checkout.path.clone()))
                .collect(),
        }
    }

    // ---- listing -----------------------------------------------------------------------------------------------

    /// Every page of one source's `list` for `checkout`, joined. Each task is without its body and names its checkout.
    fn list_all(&self, source: &Source, checkout: Option<&str>) -> Result<ListResult, SourceError> {
        let mut all = ListResult {
            tasks: Vec::new(),
            collections: Vec::new(),
            invalid: Vec::new(),
            next_cursor: None,
        };
        let mut cursor: Option<String> = None;
        let mut first = true;
        loop {
            let page = source.list(&ListParams {
                checkout: checkout.map(str::to_string),
                cursor: cursor.clone(),
            })?;
            if first {
                all.collections = page.collections;
                first = false;
            }
            all.tasks.extend(page.tasks.into_iter().map(|task| {
                let mut task = without_body(task);
                task.checkout = checkout.map(str::to_string).or(task.checkout.take());
                task
            }));
            all.invalid.extend(page.invalid.into_iter().map(|mut item| {
                item.checkout = checkout.map(str::to_string).or(item.checkout.take());
                item
            }));
            match page.next_cursor {
                Some(next) if Some(&next) == cursor.as_ref() => {
                    return Err(SourceError::Failed(format!(
                        "the source `{}` answered the same page cursor twice",
                        source.name()
                    )));
                }
                Some(next) => cursor = Some(next),
                None => return Ok(all),
            }
            if self.stopping() {
                return Err(SourceError::Unavailable(
                    "the daemon is shutting down".to_string(),
                ));
            }
        }
    }

    /// Lists `source` for each target. A target that cannot be listed gives the error.
    fn list_targets(
        &self,
        source: &Source,
        targets: &[Option<String>],
    ) -> Result<Vec<(Option<String>, ListResult)>, SourceError> {
        let mut lists = Vec::new();
        for target in targets {
            match self.list_all(source, target.as_deref()) {
                Ok(list) => lists.push((target.clone(), list)),
                // Its worktree was removed while it was listed. The next look finds the set without it.
                Err(_) if self.is_leaving(target.as_deref()) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(lists)
    }

    fn is_leaving(&self, checkout: Option<&str>) -> bool {
        checkout.is_some_and(|path| self.config.leaving.has(path))
    }

    fn keep(&self, source: &str, checkout: Option<&str>, list: &ListResult) {
        if source == scratch::SOURCE {
            return;
        }
        if let Err(error) = self.config.store.corpus_replace(
            &self.board,
            source,
            checkout,
            &list.tasks,
            &list.invalid,
        ) {
            self.log(&format!("the cache of {source} was not kept: {error}"));
        }
    }

    fn record(&self, source: &str, event: ProviderEvent, cause: Option<ChangeCause>) {
        let body = match event {
            ProviderEvent::Changed(mut task) => {
                if let Some(cause) = cause {
                    task.cause = cause;
                }
                EventBody::TaskChanged {
                    source: source.to_string(),
                    task,
                }
            }
            ProviderEvent::Renamed(rename) => EventBody::TaskRenamed {
                source: source.to_string(),
                rename,
            },
            ProviderEvent::Removed(task) => EventBody::TaskRemoved {
                source: source.to_string(),
                task,
            },
            ProviderEvent::Invalid(invalid) => EventBody::TaskInvalid {
                source: source.to_string(),
                invalid,
            },
            _ => return,
        };
        (self.config.record)(body);
    }

    // ---- the start ---------------------------------------------------------------------------------------------

    fn startup(self: &Arc<Self>) {
        let _looking = locked(&self.looking);
        let _gate = locked(&self.gate);
        let plan = self
            .config
            .sources
            .board_plan(self.board_ref(), &(self.config.tools)());
        let mut unread = None;
        let (names, exclude) = match &plan {
            Ok(plan) => {
                locked(&self.state).packs = plan.packs.clone();
                (plan.sources.clone(), plan.checkout_filter.exclude.clone())
            }
            Err(error) => {
                self.log(&format!("its sources are not read: {error:?}"));
                unread = Some(source_text(error));
                (Vec::new(), Vec::new())
            }
        };
        let checkouts = match self.discover(&exclude) {
            Ok(found) => found,
            Err(error) => {
                self.log(&error);
                unread.get_or_insert(error);
                Vec::new()
            }
        };
        let cache = locked(&self.cache).take().unwrap_or_default();
        let mut inits: BTreeMap<String, InitializeResult> = cache.sources.iter().cloned().collect();
        {
            let mut state = locked(&self.state);
            state.checkouts = checkouts.clone();
            state.unread = unread;
        }

        let mut up: Vec<(String, Source, InitializeResult)> = Vec::new();
        let mut not_up: Vec<(String, String)> = Vec::new();
        for name in std::iter::once(scratch::SOURCE.to_string()).chain(names) {
            match self.bring(&name) {
                Ok((source, init)) => {
                    if name != scratch::SOURCE
                        && let Err(error) =
                            self.config
                                .store
                                .corpus_put_source(&self.board, &name, &init)
                    {
                        self.log(&format!("the declaration of {name} was not kept: {error}"));
                    }
                    inits.insert(name.clone(), init.clone());
                    up.push((name, source, init));
                }
                Err(error) => {
                    self.failed_to_start(&name, &error);
                    not_up.push((name, source_text(&error)));
                }
            }
        }

        let cached = self.cached_corpus(&inits, &cache, &checkouts);
        let mut fresh = Corpus::default();
        fresh.set_checkouts(checkouts.clone());
        for (name, init) in &inits {
            fresh.declare_source(name, init);
        }
        // A source that did not start keeps the tasks it last listed, marked stale: the next look starts it again.
        for (name, why) in &not_up {
            if let Some(init) = inits.get(name) {
                for target in self.targets(init.scope, &checkouts) {
                    let _ = fresh.load(
                        name,
                        target.as_deref(),
                        list_from(&cache, name, target.as_deref()),
                    );
                }
                let _ = fresh.mark_stale(name, why);
            }
        }

        let mut runs = BTreeMap::new();
        let mut cached = cached;
        for (name, source, init) in &up {
            let targets = self.targets(init.scope, &checkouts);
            let mut run = Run {
                instance: source.instance(),
                watch: init.capabilities.watch,
                scope: init.scope,
                told: None,
                stale: None,
            };
            match self.list_targets(source, &targets) {
                Ok(lists) => {
                    for (target, list) in lists {
                        self.keep(name, target.as_deref(), &list);
                        if name == scratch::SOURCE {
                            let _ = cached.load(name, target.as_deref(), list.clone());
                        }
                        let _ = fresh.load(name, target.as_deref(), list);
                    }
                    self.forget_gone_checkouts(name, init.scope, &checkouts, &cache.tasks);
                }
                Err(error) => {
                    let why = source_text(&error);
                    self.log_list_failure(name, &why);
                    for target in &targets {
                        let _ = fresh.load(
                            name,
                            target.as_deref(),
                            list_from(&cache, name, target.as_deref()),
                        );
                    }
                    // What the provider said before it failed (cause, quiet) is the first mark's, not a later one's.
                    for notice in source.take_stale_notices() {
                        let _ = fresh.mark_stale_notified(name, &notice);
                    }
                    let _ = fresh.mark_stale(name, &why);
                    run.stale = Some(StaleAt {
                        whole: true,
                        checkouts: BTreeSet::new(),
                    });
                }
            }
            runs.insert(name.clone(), run);
        }

        for (source, event) in reconcile_by_source(&cached, &fresh) {
            self.record(&source, event, None);
        }
        {
            let mut state = locked(&self.state);
            state.corpus = fresh;
            state.runs = runs;
            state.refreshing = false;
        }
        self.report_checks();
        for (name, source, init) in &up {
            self.watch_and_pump(name, source, init, &checkouts);
        }
    }

    /// Reads the cache and serves it, before the thread starts and so before any provider or git is asked: what the
    /// last start declared is enough to show the cached tasks. Their checkouts are taken as they were listed, as any
    /// other worktree, until the first listing knows the board's. The first listing then replaces them.
    fn serve_cache(&self) {
        let cache = match self.config.store.corpus_cache(&self.board) {
            Ok(cache) => cache,
            Err(error) => {
                self.log(&format!("the cache is not read: {error}"));
                return;
            }
        };
        for line in &cache.dropped {
            self.log(line);
        }
        let paths: BTreeSet<&str> = cache
            .tasks
            .iter()
            .filter_map(|held| held.checkout.as_deref())
            .chain(
                cache
                    .invalid
                    .iter()
                    .filter_map(|held| held.item.checkout.as_deref()),
            )
            .collect();
        let checkouts: Vec<CheckoutInfo> = paths
            .into_iter()
            .map(|path| CheckoutInfo {
                path: path.to_string(),
                kind: CheckoutKind::Other,
                branch: None,
            })
            .collect();
        let inits: BTreeMap<String, InitializeResult> = cache.sources.iter().cloned().collect();
        let serving = self.cached_corpus(&inits, &cache, &checkouts);
        locked(&self.state).corpus = serving;
        *locked(&self.cache) = Some(cache);
    }

    /// The corpus of what the cache holds: each source declared as it last was, with the tasks and invalid items it
    /// listed in the checkouts the board has now.
    fn cached_corpus(
        &self,
        inits: &BTreeMap<String, InitializeResult>,
        cache: &CorpusCache,
        checkouts: &[CheckoutInfo],
    ) -> Corpus {
        let mut corpus = Corpus::default();
        corpus.set_checkouts(checkouts.to_vec());
        for (name, init) in inits {
            if name == scratch::SOURCE {
                continue;
            }
            corpus.declare_source(name, init);
            for target in self.targets(init.scope, checkouts) {
                let _ = corpus.load(
                    name,
                    target.as_deref(),
                    list_from(cache, name, target.as_deref()),
                );
            }
        }
        corpus
    }

    /// Drops the cache of a checkout the set no longer has.
    fn forget_gone_checkouts(
        &self,
        source: &str,
        scope: Scope,
        checkouts: &[CheckoutInfo],
        cached: &[crate::corpus_store::CachedTask],
    ) {
        if scope == Scope::Global || source == scratch::SOURCE {
            return;
        }
        let held: BTreeSet<&str> = checkouts.iter().map(|info| info.path.as_str()).collect();
        let gone: BTreeSet<&str> = cached
            .iter()
            .filter(|row| row.source == source)
            .filter_map(|row| row.checkout.as_deref())
            .filter(|checkout| !held.contains(checkout))
            .collect();
        for checkout in gone {
            let empty = ListResult {
                tasks: Vec::new(),
                collections: Vec::new(),
                invalid: Vec::new(),
                next_cursor: None,
            };
            self.keep(source, Some(checkout), &empty);
        }
    }

    /// The source `name` and what it declared. A source of a pack that is not trusted is refused and not started.
    fn bring(&self, name: &str) -> Result<(Source, InitializeResult), SourceError> {
        let source = self.source(name)?;
        let init = source.declared()?;
        Ok((source, init))
    }

    fn failed_to_start(&self, name: &str, error: &SourceError) {
        let mut state = locked(&self.state);
        let times = state
            .failing
            .get(name)
            .map_or(0, |failing| failing.times)
            .saturating_add(1);
        let wait = self.config.recheck * 2u32.saturating_pow(times).min(BACKOFF_CAP);
        let first = !state.failing.contains_key(name);
        state.failing.insert(
            name.to_string(),
            Failing {
                times,
                next: Instant::now() + wait,
                reason: source_text(error),
                refused: matches!(error, SourceError::Refused(_)),
            },
        );
        let declared = state.runs.contains_key(name);
        if declared {
            let _ = state.corpus.mark_stale(name, &source_text(error));
            // The run is marked too: a source with `watch` is listed again at a look only when its run is stale, so
            // without this mark the look that brings it back would leave its tasks marked out of date.
            if let Some(run) = state.runs.get_mut(name) {
                run.stale.get_or_insert_with(StaleAt::default).whole = true;
            }
        }
        drop(state);
        self.report_checks();
        if first {
            self.log(&format!(
                "the source {name} is not started: {}",
                source_text(error)
            ));
        }
    }

    /// Tells a source with `watch` which checkouts to watch, and starts the thread that reads its notifications.
    fn watch_and_pump(
        self: &Arc<Self>,
        name: &str,
        source: &Source,
        init: &InitializeResult,
        checkouts: &[CheckoutInfo],
    ) {
        if !init.capabilities.watch {
            return;
        }
        let told: Vec<String> = match init.scope {
            Scope::Ref => checkouts.iter().map(|info| info.path.clone()).collect(),
            Scope::Global => Vec::new(),
        };
        if let Err(error) = source.watch(&WatchParams {
            checkouts: told.clone(),
        }) {
            self.mark_source_stale(name, &source_text(&error));
            return;
        }
        if let Some(run) = locked(&self.state).runs.get_mut(name) {
            run.told = Some(told);
        }
        if let Some(provider) = source.supervised()
            && let Some(events) = provider.take_events()
        {
            let instance = source.instance();
            let inner = self.clone();
            let name = name.to_string();
            let spawned = std::thread::Builder::new()
                .name("collide-corpus-pump".to_string())
                .spawn(move || inner.pump(&name, instance, &provider, &events));
            match spawned {
                Ok(handle) => locked(&self.handles).push(handle),
                Err(error) => self.log(&format!("a notification thread did not start: {error}")),
            }
        }
    }

    /// The sources that could not check and have no dismissed item, oldest first (see [`BoardCorpus::source_checks`]).
    fn source_checks(&self) -> Vec<SourceCheck> {
        let now = (self.config.now_ms)();
        let mut state = locked(&self.state);
        let mut found: Vec<(String, String, Option<StaleCause>)> = Vec::new();
        for mark in state.corpus.stale_marks() {
            let refused = state.failing.get(&mark.source).is_some_and(|f| f.refused);
            if !mark.quiet && !refused {
                found.push((mark.source, mark.reason, mark.cause));
            }
        }
        for (name, failing) in &state.failing {
            if !failing.refused && !found.iter().any(|(source, _, _)| source == name) {
                found.push((
                    name.clone(),
                    failing.reason.clone(),
                    Some(StaleCause::Other),
                ));
            }
        }
        // What is fresh again, or no longer stale and loud, is forgotten: the next time it fails it is new.
        state
            .dismissed
            .retain(|name| found.iter().any(|(source, _, _)| source == name));
        state
            .check_since
            .retain(|name, _| found.iter().any(|(source, _, _)| source == name));
        let mut checks = Vec::new();
        for (source, reason, cause) in found {
            let since_ms = *state.check_since.entry(source.clone()).or_insert(now);
            if !state.dismissed.contains(&source) {
                checks.push(SourceCheck {
                    source,
                    reason,
                    cause,
                    since_ms,
                });
            }
        }
        checks.sort_by(|a, b| (a.since_ms, &a.source).cmp(&(b.since_ms, &b.source)));
        checks
    }

    /// The statuses declared unmapped that have no dismissed item (see [`BoardCorpus::status_checks`]).
    fn status_checks(&self) -> Vec<StatusCheck> {
        let now = (self.config.now_ms)();
        let mut state = locked(&self.state);
        let found: Vec<(String, String)> = state
            .corpus
            .unmapped_statuses()
            .into_iter()
            .map(|unmapped| (unmapped.source, unmapped.status))
            .collect();
        // A status that is mapped, or gone from the project, is forgotten: if it is unmapped again it is new.
        state.dismissed_statuses.retain(|key| found.contains(key));
        state.status_since.retain(|key, _| found.contains(key));
        let mut checks = Vec::new();
        for (source, status) in found {
            let key = (source, status);
            let since_ms = *state.status_since.entry(key.clone()).or_insert(now);
            if !state.dismissed_statuses.contains(&key) {
                let (source, status) = key;
                checks.push(StatusCheck {
                    source,
                    status,
                    since_ms,
                });
            }
        }
        checks
    }

    /// Tells `checks_changed` of the items that came or went since the last report,
    /// and nothing when the set is the same. Called wherever a mark, a failing start or a dismissal may have changed
    /// it, with no lock of the state held.
    fn report_checks(&self) {
        let _order = locked(&self.reporting);
        let board = &self.board;
        let now: BTreeSet<String> = self
            .source_checks()
            .into_iter()
            .map(|check| source_check_id(board, &check.source))
            .chain(
                self.status_checks()
                    .into_iter()
                    .map(|check| status_check_id(board, &check.source, &check.status)),
            )
            .collect();
        let (added, removed) = {
            let mut state = locked(&self.state);
            let added: Vec<String> = now.difference(&state.reported).cloned().collect();
            let removed: Vec<String> = state.reported.difference(&now).cloned().collect();
            state.reported = now;
            (added, removed)
        };
        if !added.is_empty() || !removed.is_empty() {
            (self.config.checks_changed)(&self.board, &added, &removed);
        }
    }

    fn mark_source_stale(&self, name: &str, reason: &str) {
        let mut state = locked(&self.state);
        let _ = state.corpus.mark_stale(name, reason);
        if let Some(run) = state.runs.get_mut(name) {
            run.stale.get_or_insert_with(StaleAt::default).whole = true;
        }
        drop(state);
        self.report_checks();
    }

    // ---- the looks ---------------------------------------------------------------------------------------------

    /// One recheck: the checkout set, then each source of the line.
    fn look(self: &Arc<Self>) {
        self.look_of(None);
    }

    /// One recheck, or with `only` a look at that source alone, now: its backoff is ended and its list is read again
    /// whether or not it was stale. The checkout set is left as the last full look had it, so the other sources still
    /// see the change at their own look.
    fn look_of(self: &Arc<Self>, only: Option<&str>) {
        self.look_once(only);
        // A look makes a source stale or fresh, or starts one that did not start.
        self.report_checks();
    }

    fn look_once(self: &Arc<Self>, only: Option<&str>) {
        let _looking = locked(&self.looking);
        if let Some(name) = only {
            if let Some(failing) = locked(&self.state).failing.get_mut(name) {
                failing.next = Instant::now();
            }
            let checkouts = locked(&self.state).checkouts.clone();
            self.look_at(name, &checkouts, false, true);
            return;
        }
        let wanted = std::mem::take(&mut locked(&self.state).wanted);
        let plan = match self
            .config
            .sources
            .board_plan(self.board_ref(), &(self.config.tools)())
        {
            Ok(plan) => plan,
            Err(error) => {
                self.note_unread(
                    source_text(&error),
                    &format!("its sources are not read: {error:?}"),
                );
                return;
            }
        };
        let checkouts = match self.discover(&plan.checkout_filter.exclude) {
            Ok(found) => found,
            Err(error) => {
                self.note_unread(error.clone(), &error);
                return;
            }
        };
        self.note_read();
        locked(&self.state).packs = plan.packs.clone();
        let changed = {
            let state = locked(&self.state);
            state.checkouts != checkouts
        };
        let mut names = vec![scratch::SOURCE.to_string()];
        names.extend(plan.sources);
        // A source the line no longer names is not a failure of the board.
        locked(&self.state)
            .failing
            .retain(|name, _| names.contains(name));
        for name in names {
            self.look_at(&name, &checkouts, changed, wanted.contains(&name));
        }
        if changed {
            let mut state = locked(&self.state);
            state.corpus.set_checkouts(checkouts.clone());
            state.checkouts = checkouts;
        }
    }

    fn look_at(
        self: &Arc<Self>,
        name: &str,
        checkouts: &[CheckoutInfo],
        checkouts_changed: bool,
        hinted: bool,
    ) {
        if let Some(failing) = locked(&self.state).failing.get(name)
            && Instant::now() < failing.next
        {
            return;
        }
        let (source, init) = match self.bring(name) {
            Ok(brought) => {
                locked(&self.state).failing.remove(name);
                brought
            }
            Err(error) => {
                self.failed_to_start(name, &error);
                return;
            }
        };
        let known = {
            let state = locked(&self.state);
            state.runs.get(name).map(|run| {
                (
                    run.instance,
                    run.watch,
                    run.told.clone(),
                    run.stale.is_some(),
                )
            })
        };
        let targets = self.targets(init.scope, checkouts);
        match known {
            None => {
                // New to the corpus: its pack was trusted since the start, or it did not start before.
                self.declare(name, &source, &init);
                self.relist(name, &source, &targets, &[], ChangeCause::Worktree);
                self.watch_and_pump(name, &source, &init, checkouts);
            }
            Some((instance, _, _, _)) if instance != source.instance() => {
                // A new provider: told nothing of the old one's watch, with a stream of its own.
                self.declare(name, &source, &init);
                self.relist(name, &source, &targets, &[], ChangeCause::Worktree);
                self.watch_and_pump(name, &source, &init, checkouts);
            }
            Some((_, watching, told, stale)) => {
                let gone = self.gone_checkouts(checkouts);
                let moved = checkouts_changed && init.scope == Scope::Ref;
                let provider = source.supervised();
                let ended = watching && provider.as_ref().is_some_and(|p| !p.is_running());
                if watching && (moved || ended) {
                    let told_now: Vec<String> =
                        checkouts.iter().map(|info| info.path.clone()).collect();
                    let same = told.as_ref() == Some(&told_now);
                    if ended || !same {
                        match source.watch(&WatchParams {
                            checkouts: if init.scope == Scope::Ref {
                                told_now.clone()
                            } else {
                                Vec::new()
                            },
                        }) {
                            Ok(()) => {
                                if let Some(run) = locked(&self.state).runs.get_mut(name) {
                                    run.told = Some(told_now);
                                }
                            }
                            Err(error) => {
                                self.mark_source_stale(name, &source_text(&error));
                                return;
                            }
                        }
                    }
                }
                if moved || ended || !watching || stale || hinted {
                    let which = if stale && !moved && !ended && watching && !hinted {
                        self.stale_targets(name, &targets)
                    } else {
                        targets.clone()
                    };
                    let empty: Vec<String> = if moved { gone } else { Vec::new() };
                    self.relist(name, &source, &which, &empty, ChangeCause::Worktree);
                }
            }
        }
    }

    /// The checkouts the corpus lists that the set no longer has.
    fn gone_checkouts(&self, now: &[CheckoutInfo]) -> Vec<String> {
        let state = locked(&self.state);
        state
            .checkouts
            .iter()
            .filter(|old| !now.iter().any(|info| info.path == old.path))
            .map(|old| old.path.clone())
            .collect()
    }

    /// The targets a stale source lists again: the checkouts it said it could not read, else all.
    fn stale_targets(&self, name: &str, all: &[Option<String>]) -> Vec<Option<String>> {
        let state = locked(&self.state);
        match state.runs.get(name).and_then(|run| run.stale.as_ref()) {
            Some(stale) if !stale.whole && !stale.checkouts.is_empty() => all
                .iter()
                .filter(|target| {
                    target
                        .as_ref()
                        .is_some_and(|checkout| stale.checkouts.contains(checkout))
                })
                .cloned()
                .collect(),
            _ => all.to_vec(),
        }
    }

    fn declare(&self, name: &str, source: &Source, init: &InitializeResult) {
        if name != scratch::SOURCE
            && let Err(error) = self.config.store.corpus_put_source(&self.board, name, init)
        {
            self.log(&format!("the declaration of {name} was not kept: {error}"));
        }
        let mut state = locked(&self.state);
        state.corpus.declare_source(name, init);
        let stale = state.runs.remove(name).and_then(|run| run.stale);
        state.runs.insert(
            name.to_string(),
            Run {
                instance: source.instance(),
                watch: init.capabilities.watch,
                scope: init.scope,
                told: None,
                stale,
            },
        );
    }

    /// Lists `source` again for `targets`, empties `gone` checkouts, and records what differs from what the corpus
    /// held, with `cause`. A list that fails marks the source stale and changes nothing else.
    fn relist(
        &self,
        name: &str,
        source: &Source,
        targets: &[Option<String>],
        gone: &[String],
        cause: ChangeCause,
    ) {
        let _gate = locked(&self.gate);
        let lists = match self.list_targets(source, targets) {
            Ok(lists) => lists,
            Err(error) => {
                let why = source_text(&error);
                self.log_list_failure(name, &why);
                let notices = source.take_stale_notices();
                {
                    let mut state = locked(&self.state);
                    for notice in notices
                        .into_iter()
                        .filter(|notice| !self.is_leaving(notice.checkout.as_deref()))
                    {
                        apply_stale(&mut state, name, notice);
                    }
                }
                self.mark_source_stale(name, &why);
                return;
            }
        };
        let mut state = locked(&self.state);
        let before = state.corpus.clone();
        for (target, list) in lists {
            self.keep(name, target.as_deref(), &list);
            let _ = state.corpus.load(name, target.as_deref(), list);
        }
        for checkout in gone {
            let empty = ListResult {
                tasks: Vec::new(),
                collections: Vec::new(),
                invalid: Vec::new(),
                next_cursor: None,
            };
            self.keep(name, Some(checkout), &empty);
            let _ = state.corpus.load(name, Some(checkout), empty);
        }
        let _ = state.corpus.mark_fresh(name);
        state.dismissed.remove(name);
        state.check_since.remove(name);
        if let Some(run) = state.runs.get_mut(name) {
            run.stale = None;
        }
        let events = reconcile_by_source(&before, &state.corpus);
        drop(state);
        for (event_source, event) in events {
            let cause = match &event {
                ProviderEvent::Changed(changed) if changed.checkout.is_none() => {
                    ChangeCause::Remote
                }
                _ => cause,
            };
            self.record(&event_source, event, Some(cause));
        }
        self.report_checks();
    }

    // ---- the notifications -------------------------------------------------------------------------------------

    /// Reads one provider's notifications until it is stopped or the daemon is.
    fn pump(
        self: &Arc<Self>,
        name: &str,
        instance: u64,
        provider: &SupervisedProvider,
        events: &Receiver<ProviderEvent>,
    ) {
        loop {
            match events.recv_timeout(SLICE) {
                Ok(event) => self.handle(name, instance, event),
                Err(RecvTimeoutError::Timeout) => {
                    if self.stopping() || provider.is_stopped() {
                        return;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn handle(&self, name: &str, instance: u64, event: ProviderEvent) {
        if matches!(event, ProviderEvent::Redeclare(_)) {
            self.redeclare(name, instance);
            return;
        }
        let stale = matches!(event, ProviderEvent::Stale(_));
        self.handled(name, event);
        if stale {
            self.report_checks();
        }
    }

    /// `source.redeclare`: stops the provider that sent it, and wants a look at the source, which starts a new one and
    /// so declares and lists again. Done outside the gate: stopping waits for the child to end. A start that was
    /// already replaced is not stopped, so two of them in one start give one start. It is no crash. A source that asks
    /// more than `REDECLARE_LIMIT` times in `REDECLARE_WINDOW` has the extra asks logged and dropped (ts-0313-vw).
    fn redeclare(&self, name: &str, instance: u64) {
        let asked = self
            .config
            .sources
            .restart_source(&self.board, name, instance);
        if asked == Redeclared::Dropped {
            self.log(&format!(
                "{name} asked to be declared again too often (more than {REDECLARE_LIMIT} times in {} minutes): \
                 this ask is dropped, and its provider keeps running with what it declared",
                REDECLARE_WINDOW.as_secs() / 60
            ));
            return;
        }
        self.log(&format!(
            "{name} asked to be declared again: its provider is started again"
        ));
        locked(&self.state).wanted.insert(name.to_string());
    }

    fn handled(&self, name: &str, event: ProviderEvent) {
        let _gate = locked(&self.gate);
        match event {
            ProviderEvent::Changed(changed) => self.changed(name, changed),
            ProviderEvent::Renamed(rename) => self.renamed(name, rename),
            ProviderEvent::Removed(removed) => {
                let checkouts = self.copies_of(&removed.key, removed.checkout.as_deref());
                {
                    let mut state = locked(&self.state);
                    let _ = state.corpus.apply_removed(name, &removed);
                }
                for checkout in &checkouts {
                    self.drop_row(name, checkout.as_deref(), &removed.key);
                }
                self.record(name, ProviderEvent::Removed(removed), None);
            }
            ProviderEvent::Invalid(item) => {
                {
                    let mut state = locked(&self.state);
                    let _ = state.corpus.apply_invalid(name, &item);
                }
                if let Err(error) = self
                    .config
                    .store
                    .corpus_put_invalid(&self.board, name, &item)
                {
                    self.log(&format!("the cache of {name} was not kept: {error}"));
                }
                self.record(name, ProviderEvent::Invalid(item), None);
            }
            ProviderEvent::Collision(_) => {
                locked(&self.state).wanted.insert(name.to_string());
            }
            ProviderEvent::Collections(change) => self.collections_changed(name, &change),
            ProviderEvent::Stale(stale) if self.is_leaving(stale.checkout.as_deref()) => {}
            ProviderEvent::Stale(stale) => apply_stale(&mut locked(&self.state), name, stale),
            // Taken by `handle`, which is outside the gate.
            ProviderEvent::Redeclare(_) => {}
            ProviderEvent::Unreadable { method, detail } => {
                self.log(&format!(
                    "{name} sent {method} that is not readable: {detail}"
                ));
            }
        }
    }

    fn changed(&self, name: &str, changed: TaskChanged) {
        let triple = (
            changed.key.clone(),
            changed.checkout.clone(),
            changed.version.clone(),
        );
        {
            let mut state = locked(&self.state);
            if let Some(at) = state.written.iter().position(|held| *held == triple) {
                state.written.remove(at);
                return;
            }
            // The second report of a move, or the report of one a listing found first: it was recorded then. A report
            // with no move is let through: what a task derives from others changes with its version as it was.
            let held = state
                .corpus
                .resolve_key(&changed.key)
                .and_then(|key| state.corpus.copy(&key, changed.checkout.as_deref()));
            let moves = changed.from != changed.to;
            if held.is_some_and(|task| {
                moves && task.version == changed.version && changed.to.as_ref() == Some(&task.state)
            }) {
                return;
            }
        }
        let applied = locked(&self.state)
            .corpus
            .apply_changed(name, &changed, None);
        match applied {
            Ok(collide_core::corpus::Applied::Done) => {}
            Ok(collide_core::corpus::Applied::NeedsTask) => {
                let fetched = self.fetch(name, &changed.key, changed.checkout.as_deref());
                if fetched.is_none() {
                    self.log(&format!(
                        "{} changed but the source did not give it",
                        changed.key
                    ));
                }
                let mut state = locked(&self.state);
                match fetched {
                    Some(task) => {
                        let task = keeping_collections(&state.corpus, &changed, task);
                        let _ = state.corpus.apply_changed(name, &changed, Some(task));
                    }
                    None => {
                        // A copy that is held still takes the new state and version; the rest waits for a listing.
                        if !matches!(
                            state.corpus.apply_state(name, &changed),
                            Ok(collide_core::corpus::Applied::Done)
                        ) {
                            return;
                        }
                    }
                }
            }
            Err(error) => {
                self.log(&format!(
                    "a change of {} was not applied: {error}",
                    changed.key
                ));
                return;
            }
        }
        if changed.to.is_none() {
            self.drop_row(name, changed.checkout.as_deref(), &changed.key);
        } else {
            self.keep_copy(name, &changed.key, changed.checkout.as_deref());
        }
        self.record(name, ProviderEvent::Changed(changed), None);
    }

    /// `collections.changed`: the corpus takes the collections and the members' places, and the cache the copies that
    /// moved. Each copy that moved records a `TaskChanged` that names its `collections` (ts-0182-ad): the Tasks page
    /// reads the board again on an event, and a task that only changed epic has no other word to say it did. The item's
    /// own change, if there was one, has its own event.
    fn collections_changed(&self, name: &str, change: &CollectionsChanged) {
        let (before, moved) = {
            let mut state = locked(&self.state);
            let before: BTreeMap<String, Vec<String>> = change
                .members
                .iter()
                .filter_map(|member| {
                    let copy = state.corpus.copy(&member.key, change.checkout.as_deref())?;
                    Some((member.key.clone(), copy.collections.clone()))
                })
                .collect();
            (before, state.corpus.apply_collections(name, change))
        };
        match moved {
            Ok(keys) => {
                for key in keys {
                    self.keep_copy(name, &key, change.checkout.as_deref());
                    let old = before.get(&key).map_or(&[][..], Vec::as_slice);
                    self.record_moved(name, &key, old, change.checkout.as_deref());
                }
            }
            Err(error) => self.log(&format!("a change of collections was not applied: {error}")),
        }
    }

    /// Records the `TaskChanged` of a copy whose collections moved from `old`: its state and version are as they were.
    fn record_moved(&self, name: &str, key: &str, old: &[String], checkout: Option<&str>) {
        let Some(task) = locked(&self.state).corpus.copy(key, checkout).cloned() else {
            return;
        };
        let set = |items: &[String]| -> Vec<serde_json::Value> {
            items.iter().map(|item| item.as_str().into()).collect()
        };
        let added: Vec<String> = task
            .collections
            .iter()
            .filter(|item| !old.contains(item))
            .cloned()
            .collect();
        let removed: Vec<String> = old
            .iter()
            .filter(|item| !task.collections.contains(item))
            .cloned()
            .collect();
        let note = TaskChanged {
            key: key.to_string(),
            version: task.version.clone(),
            from: Some(task.state.clone()),
            to: Some(task.state.clone()),
            diff: BTreeMap::from([(
                "collections".to_string(),
                collide_core::change::FieldDiff::Set {
                    added: set(&added),
                    removed: set(&removed),
                },
            )]),
            cause: ChangeCause::Worktree,
            actor: None,
            automated: None,
            checkout: checkout.map(str::to_string),
        };
        self.record(name, ProviderEvent::Changed(note), None);
    }

    fn renamed(&self, name: &str, rename: collide_core::change::Rename) {
        let moved = self.copies_of(&rename.from, rename.checkout.as_deref());
        // The renamed copy keeps its old id until it is listed again, so the one task is fetched first, and the
        // rename and the fetched task go in together: a list never shows the new key with the old id.
        let fetched = self.fetch(name, &rename.to, rename.checkout.as_deref());
        {
            let mut state = locked(&self.state);
            let _ = state.corpus.apply_renamed(name, &rename);
            if let Some(task) = fetched {
                let checkout = task.checkout.clone().or(rename.checkout.clone());
                let note = TaskChanged {
                    key: rename.to.clone(),
                    version: task.version.clone(),
                    from: None,
                    to: Some(task.state.clone()),
                    diff: Default::default(),
                    cause: ChangeCause::Worktree,
                    actor: None,
                    automated: None,
                    checkout,
                };
                let _ = state.corpus.apply_changed(name, &note, Some(task));
            }
        }
        for checkout in &moved {
            self.drop_row(name, checkout.as_deref(), &rename.from);
        }
        for checkout in &moved {
            self.keep_copy(name, &rename.to, checkout.as_deref());
        }
        self.record(name, ProviderEvent::Renamed(rename), None);
    }

    /// The checkouts that hold a copy of `key`, or the one named.
    fn copies_of(&self, key: &str, checkout: Option<&str>) -> Vec<Option<String>> {
        if let Some(checkout) = checkout {
            return vec![Some(checkout.to_string())];
        }
        let state = locked(&self.state);
        let copies = state.corpus.get(key).copies;
        if copies.is_empty() {
            vec![None]
        } else {
            copies.into_iter().map(|copy| Some(copy.checkout)).collect()
        }
    }

    fn fetch(&self, name: &str, key: &str, checkout: Option<&str>) -> Option<Task> {
        let source = self.source(name).ok()?;
        match source.get(&GetParams {
            id: short_of(key).to_string(),
            checkout: checkout.map(str::to_string),
        }) {
            Ok(got) => got.task.map(without_body),
            Err(error) => {
                self.log(&format!("{key} was not fetched: {}", source_text(&error)));
                None
            }
        }
    }

    fn drop_row(&self, source: &str, checkout: Option<&str>, key: &str) {
        if let Err(error) = self
            .config
            .store
            .corpus_drop_task(&self.board, source, checkout, key)
        {
            self.log(&format!("the cache of {source} was not kept: {error}"));
        }
    }

    /// Puts the corpus's copy of `key` in `checkout` into the cache.
    fn keep_copy(&self, source: &str, key: &str, checkout: Option<&str>) {
        let copy = locked(&self.state).corpus.copy(key, checkout).cloned();
        if let Some(task) = copy
            && let Err(error) =
                self.config
                    .store
                    .corpus_put_task(&self.board, source, checkout, &task)
        {
            self.log(&format!("the cache of {source} was not kept: {error}"));
        }
    }

    // ---- a write -----------------------------------------------------------------------------------------------

    /// The checkout the corpus holds a written copy in. A source that names one on its task has it. One that is
    /// ref-scoped and names none (the plan pack never does) is held in the checkout the write went to, as the list of
    /// that checkout holds it: a copy in no checkout would sit beside the listed one for as long as the daemon runs.
    fn written_checkout(
        &self,
        source: &str,
        task: &Task,
        written_in: Option<&str>,
    ) -> Option<String> {
        if task.checkout.is_some() {
            return task.checkout.clone();
        }
        let state = locked(&self.state);
        if state.runs.get(source)?.scope != Scope::Ref {
            return None;
        }
        let wrote = canonical(Path::new(
            written_in.unwrap_or(&self.root.to_string_lossy()),
        ));
        state
            .checkouts
            .iter()
            .find(|info| canonical(Path::new(&info.path)) == wrote)
            .map(|info| info.path.clone())
    }

    fn note_write(
        &self,
        source: &str,
        task: &Task,
        items: &[Effect],
        files: &[String],
        written_in: Option<&str>,
    ) {
        let task = &Task {
            checkout: self.written_checkout(source, task, written_in),
            ..task.clone()
        };
        locked(&self.state)
            .corpus
            .clear_invalid(source, task.checkout.as_deref(), files);
        let kept = source != scratch::SOURCE;
        let cause = if kept {
            ChangeCause::Worktree
        } else {
            ChangeCause::Store
        };
        for effect in items {
            let note = TaskChanged {
                key: effect.key.clone(),
                version: effect.version.clone(),
                from: effect.from.clone(),
                to: effect.to.clone(),
                diff: Default::default(),
                cause,
                actor: None,
                automated: None,
                checkout: task.checkout.clone(),
            };
            let primary = effect.key == task.key;
            let applied = {
                let mut state = locked(&self.state);
                let given = primary.then(|| without_body(task.clone()));
                match state.corpus.apply_changed(source, &note, given) {
                    Ok(collide_core::corpus::Applied::Done) => true,
                    Ok(collide_core::corpus::Applied::NeedsTask) | Err(_) => false,
                }
            };
            if !applied || !kept {
                continue;
            }
            if effect.to.is_none() {
                self.drop_row(source, task.checkout.as_deref(), &effect.key);
            } else {
                self.keep_copy(source, &effect.key, task.checkout.as_deref());
            }
            let mut state = locked(&self.state);
            state.written.push_back((
                effect.key.clone(),
                task.checkout.clone(),
                effect.version.clone(),
            ));
            while state.written.len() > WRITTEN_KEPT {
                state.written.pop_front();
            }
        }
    }
}

/// The fetched task of a changed item, with the collections the corpus holds for that copy. A task's collections come
/// from `collections.changed` and not from `task.changed`, so a copy that is held keeps them; a task that is new to
/// the corpus has the ones the source gave with it.
fn keeping_collections(corpus: &Corpus, changed: &TaskChanged, mut task: Task) -> Task {
    let held = corpus
        .resolve_key(&changed.key)
        .and_then(|key| corpus.copy(&key, changed.checkout.as_deref()));
    if let Some(held) = held {
        task.collections = held.collections.clone();
    }
    task
}

/// What the cache holds of one source in one checkout, as a complete `list`.
fn list_from(cache: &CorpusCache, source: &str, checkout: Option<&str>) -> ListResult {
    ListResult {
        tasks: cache
            .tasks
            .iter()
            .filter(|held| held.source == source && held.checkout.as_deref() == checkout)
            .map(|held| held.task.clone())
            .collect(),
        collections: Vec::new(),
        invalid: cache
            .invalid
            .iter()
            .filter(|held| held.source == source && held.item.checkout.as_deref() == checkout)
            .map(|held| held.item.clone())
            .collect(),
        next_cursor: None,
    }
}

fn source_text(error: &SourceError) -> String {
    match error {
        SourceError::Refused(text)
        | SourceError::NoSource(text)
        | SourceError::Unavailable(text)
        | SourceError::Unsupported(text)
        | SourceError::Failed(text) => text.clone(),
    }
}
