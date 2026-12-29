//! The sources of a board (ts-0113-ck; 0.10, Planning sources; 0.9, Trust): where the daemon finds the provider
//! behind a task key and calls it. A source is named by its provider's key in a pack's `providers:`, and a board has
//! one source of each name, besides the built-in `scratch` source that lives in the store.
//!
//! **What a board's sources are.** Each request reads the line the board's checkout is on ([`Lines::for_sources`]):
//! the commit its ref names now, never the working copy. The sources are the providers of the packs that line loaded.
//! A name two packs declare is the board's own pack over the built-in one (`collide/plan` gives way to the pack a board
//! lists), and two packs that are not built in make no source of that name: the line reports it ([`source_problems`])
//! and a request for the source is refused with the same words.
//!
//! **When a provider starts.** At the first request for its source, not when the line opens, so opening a board runs no
//! repo code. A provider of a pack that is not built in starts only while the line is trusted at its current hash: a
//! committed change to what runs makes the line untrusted, and the provider that was running is stopped by the next
//! request on the board. It starts in the cache's copy of the pack's snapshot ([`provider_launch`]), with the captured
//! base environment, the pack's data folder, and `initialize` carrying the pack's settings through the layers and the
//! board's root. A secret is read from the secret store then, and goes nowhere but into that `initialize`.
//!
//! **What is kept.** Per board, one [`Slot`] for each source, kept while the pack's folder in the cache is the same one
//! and the line is trusted, so a commit that changes nothing a provider runs does not restart it. A settings change
//! reaches a provider by a restart: a slot also keeps what its provider was started with (a digest of the pack's
//! settings and the board block), and a look that finds another digest stops the provider and the next use starts a
//! new one.
//!
//! **One write.** [`Source::apply`] is what the daemon calls for every source's write, scratch included; the daemon's
//! one function around it records the event. The line lock, the busy root and the queue of `ts-0114-hr` go there.

use crate::base_env::BaseEnvironment;
use crate::board_lines::{LineError, SourceLine};
use crate::board_load::{LoadedLine, LoadedPack, PackOrigin};
use crate::config_get::{BoardRef, ConfigService};
use crate::github_origin::board_info;
use crate::provider_launch::provider_launch;
use crate::scratch::{self, ScratchSource};
use crate::store::Store;
use crate::supervisor::{SupervisedProvider, SupervisorPolicy};
use collide_core::adapter::EnvStrip;
use collide_core::board::CheckoutFilter;
use collide_core::change::{Effect, FieldDiff, ItemState};
use collide_core::events::EventBody;
use collide_core::owner::TrustState;
use collide_core::ports::{ProviderError, TaskProvider};
use collide_core::provider::{
    ApplyParams, ApplyResult, BoardInfo, ChangeCause, GetParams, GetResult, InitializeParams,
    InitializeResult, ListParams, ListResult, PreviewResult, Scope, SourceStale, TaskChanged,
    WatchParams,
};
use collide_core::roles::{check_roles, read_roles};
use collide_core::workflow::Workflow;
use serde_json::json;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsStr;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Why a source gave no answer. The daemon words each as an owner error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    /// The state refuses the request: the line does not load, it is not trusted, or two packs claim the source.
    Refused(String),
    /// The line has no source of that name.
    NoSource(String),
    /// The source cannot be reached now: it is gone, or the daemon is stopping.
    Unavailable(String),
    /// The source does not do what was asked.
    Unsupported(String),
    /// Anything else: the line's home, git, the launch, the provider's own failure.
    Failed(String),
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

// ---- which packs provide which source -----------------------------------------------------------------------------

/// One source of a line: its name and the provider that gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub name: String,
    pub pack: String,
    pub provider: String,
    pub origin: PackOrigin,
    pub dir: PathBuf,
    /// What `start` would send the provider, as a digest ([`Sources::digested`]). Empty until it is computed: [`plan`]
    /// reads the line only, and the settings and the checkout's `origin` are not in it.
    pub digest: String,
}

/// A source name that more packs declare than one source can have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    pub name: String,
    pub packs: Vec<String>,
}

impl Clash {
    pub fn message(&self) -> String {
        format!(
            "the source `{}` is declared by {}, so no pack provides it on this board: keep one of them",
            self.name,
            self.packs
                .iter()
                .map(|pack| format!("`{pack}`"))
                .collect::<Vec<_>>()
                .join(" and ")
        )
    }
}

/// The sources of a loaded line, and the names that clash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub sources: Vec<Planned>,
    pub clashes: Vec<Clash>,
}

/// The sources a line's packs give. One pack that declares a name, or one that is not built in beside the built-in
/// one that also does, provides it; two that are not built in, or a pack and the built-in `scratch`, do not.
pub fn plan(line: &LoadedLine) -> Plan {
    let mut declared: BTreeMap<&str, Vec<(&LoadedPack, &str)>> = BTreeMap::new();
    for pack in &line.packs {
        for provider in pack.manifest.providers.keys() {
            declared
                .entry(provider.as_str())
                .or_default()
                .push((pack, provider.as_str()));
        }
    }
    let mut plan = Plan::default();
    for (name, found) in declared {
        let own: Vec<_> = found
            .iter()
            .filter(|(pack, _)| pack.origin != PackOrigin::Builtin)
            .collect();
        let scratch_clash = name == scratch::SOURCE;
        if own.len() > 1 || (scratch_clash && !own.is_empty()) {
            let mut packs: Vec<String> = Vec::new();
            if scratch_clash {
                packs.push("the built-in scratch source".to_string());
            }
            packs.extend(own.iter().map(|(pack, _)| pack.name.clone()));
            plan.clashes.push(Clash {
                name: name.to_string(),
                packs,
            });
            continue;
        }
        let (pack, provider) = own.first().map(|found| **found).unwrap_or(found[0]);
        plan.sources.push(Planned {
            name: name.to_string(),
            pack: pack.name.clone(),
            provider: provider.to_string(),
            origin: pack.origin,
            dir: pack.dir.clone(),
            digest: String::new(),
        });
    }
    plan
}

/// The built-in pack whose workflows every board has.
pub(crate) const BUILTIN_WORKFLOWS: &str = "collide";

/// The name of the planning source: the provider `collide/plan` declares, which a board's own pack may replace.
pub const PLANNING_SOURCE: &str = "plan";

/// What `roles` gets wrong against the kinds `declared` by `planned`, when it is the planning source (ts-0135-cx; 0.10,
/// Planning sources): a kind a role names that the source does not have, one line each. A value that is not a map of
/// roles is a problem too. The source works either way.
fn role_problems(
    planned: &Planned,
    roles: Option<&serde_json::Value>,
    declared: &InitializeResult,
) -> Vec<String> {
    let Some(roles) = roles.filter(|_| planned.name == PLANNING_SOURCE) else {
        return Vec::new();
    };
    match read_roles(roles) {
        Ok(roles) => check_roles(&roles, &planned.name, &declared.kinds)
            .problems
            .iter()
            .map(ToString::to_string)
            .collect(),
        Err(message) => vec![message],
    }
}

/// What a line reports about its sources, one line each: the names two packs declare.
pub fn source_problems(line: &LoadedLine) -> Vec<String> {
    plan(line).clashes.iter().map(Clash::message).collect()
}

// ---- the events of a write ----------------------------------------------------------------------------------------

/// The `task.changed` event of one effect of a write: its key, version and states, and the fields that differ between
/// them (the status always, and the category when it moved). The actor is the event's, set by the daemon from the
/// connection, and the source names none of its own. `cause` is where the change was made, and `checkout` the copy it
/// was made in, for a ref-scoped source.
pub fn changed_event(
    source: &str,
    effect: &Effect,
    cause: ChangeCause,
    checkout: Option<String>,
) -> EventBody {
    let status = |state: &Option<ItemState>| match state {
        Some(state) => json!(state.status),
        None => serde_json::Value::Null,
    };
    let category = |state: &Option<ItemState>| match state {
        Some(state) => json!(state.category),
        None => serde_json::Value::Null,
    };
    let mut diff = BTreeMap::from([(
        "status".to_string(),
        FieldDiff::Changed {
            from: status(&effect.from),
            to: status(&effect.to),
        },
    )]);
    if category(&effect.from) != category(&effect.to) {
        diff.insert(
            "category".to_string(),
            FieldDiff::Changed {
                from: category(&effect.from),
                to: category(&effect.to),
            },
        );
    }
    EventBody::TaskChanged {
        source: source.to_string(),
        task: TaskChanged {
            key: effect.key.clone(),
            version: effect.version.clone(),
            from: effect.from.clone(),
            to: effect.to.clone(),
            diff,
            cause,
            actor: None,
            automated: None,
            checkout,
        },
    }
}

// ---- one source ---------------------------------------------------------------------------------------------------

enum Backing {
    Scratch(ScratchSource),
    Pack(Arc<SupervisedProvider>),
}

/// A source ready to be called: what the daemon's three task methods go through.
pub struct Source {
    name: String,
    /// The pack that provides it, `None` for the scratch source.
    pack: Option<String>,
    backing: Backing,
    /// What the provider answered to `initialize` when it started. `None` for the scratch source, which is asked.
    init: Option<InitializeResult>,
    /// Which start of the provider this is: a new one after the provider was stopped or its pack changed. 0 for the
    /// scratch source.
    instance: u64,
}

impl Source {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the source declared `scope: global`: its tasks have one state, held by a service (GitHub), and a write
    /// goes there, not into a checkout. The scratch source declares nothing and is not global.
    pub fn is_global(&self) -> bool {
        self.init
            .as_ref()
            .is_some_and(|init| init.scope == Scope::Global)
    }

    /// The cause of a change this source's write makes: `store` for the scratch source, which lives in Collide's own
    /// store, `remote` for a global source, whose change lives on the service's side, and `worktree` for a pack's
    /// other source, which writes into the checkout it is given.
    pub fn write_cause(&self) -> ChangeCause {
        match self.backing {
            Backing::Scratch(_) => ChangeCause::Store,
            Backing::Pack(_) if self.is_global() => ChangeCause::Remote,
            Backing::Pack(_) => ChangeCause::Worktree,
        }
    }

    /// Whether this source's write goes into a checkout, so it waits for a busy one and for the line lock (ts-0114-hr).
    /// A scratch write lives in Collide's store and a global source's on its service: neither touches one.
    pub fn writes_checkout(&self) -> bool {
        matches!(self.backing, Backing::Pack(_)) && !self.is_global()
    }

    /// The checkout of a write as the source takes it: none for a global source, whatever the caller named.
    pub fn checkout_of<'a>(&self, apply: &'a ApplyParams) -> Option<&'a str> {
        if self.is_global() {
            None
        } else {
            apply.checkout.as_deref()
        }
    }

    /// `apply` without the checkout a global source is not given.
    fn for_provider(&self, apply: &ApplyParams) -> ApplyParams {
        let mut given = apply.clone();
        given.checkout = self.checkout_of(apply).map(str::to_string);
        given
    }

    /// What the source declared at `initialize`: its scope, statuses, kinds, links and capabilities.
    pub fn declared(&self) -> Result<InitializeResult, SourceError> {
        match &self.init {
            Some(init) => Ok(init.clone()),
            None => self
                .provider()
                .initialize(&InitializeParams {
                    config: BTreeMap::new(),
                    root: String::new(),
                    // Only the scratch source gets here, and it reads nothing of the board.
                    board: None,
                })
                .map_err(|e| self.failed(e)),
        }
    }

    /// Which start of the provider this is (see the field). A different number than before is a new provider: it was
    /// told nothing of the old one's `watch`, and its notifications come on a stream of their own.
    pub fn instance(&self) -> u64 {
        self.instance
    }

    /// The pack's supervised provider, `None` for the scratch source. The corpus reads its notifications, and whether
    /// it is running, gone or stopped.
    pub fn supervised(&self) -> Option<Arc<SupervisedProvider>> {
        match &self.backing {
            Backing::Scratch(_) => None,
            Backing::Pack(provider) => Some(provider.clone()),
        }
    }

    /// The `source.stale` notices the source sent before its pump started, taken out of its notifications. A failed
    /// call is marked with what they say first (see [`SupervisedProvider::take_stale_notices`]). None for scratch.
    pub fn take_stale_notices(&self) -> Vec<SourceStale> {
        self.supervised()
            .map(|provider| provider.take_stale_notices())
            .unwrap_or_default()
    }

    /// Tells the source which checkouts to watch; each call replaces the set (0.10, Protocol).
    pub fn watch(&self, params: &WatchParams) -> Result<(), SourceError> {
        self.provider()
            .watch(params)
            .map(|_| ())
            .map_err(|e| self.failed(e))
    }

    fn provider(&self) -> &dyn TaskProvider {
        match &self.backing {
            Backing::Scratch(scratch) => scratch,
            Backing::Pack(provider) => provider.as_ref(),
        }
    }

    /// One page of the source's tasks. The corpus (`ts-0116-wh`) is its caller.
    pub fn list(&self, params: &ListParams) -> Result<ListResult, SourceError> {
        self.provider().list(params).map_err(|e| self.failed(e))
    }

    pub fn get(&self, params: &GetParams) -> Result<GetResult, SourceError> {
        self.provider().get(params).map_err(|e| self.failed(e))
    }

    /// The one call every source's write goes through.
    pub fn apply(&self, params: &ApplyParams) -> Result<ApplyResult, SourceError> {
        self.provider()
            .apply(&self.for_provider(params))
            .map_err(|e| self.failed(e))
    }

    pub fn preview(&self, params: &ApplyParams) -> Result<PreviewResult, SourceError> {
        self.provider()
            .preview(&self.for_provider(params))
            .map_err(|e| self.failed(e))
    }

    fn named(&self) -> String {
        match &self.pack {
            Some(pack) => format!("the source `{}` of pack `{pack}`", self.name),
            None => format!("the source `{}`", self.name),
        }
    }

    fn failed(&self, error: ProviderError) -> SourceError {
        match error {
            ProviderError::Gone => {
                let why = match &self.backing {
                    Backing::Pack(provider) => provider
                        .last_failure()
                        .map(|why| format!("; the last failure: {why}"))
                        .unwrap_or_default(),
                    Backing::Scratch(_) => String::new(),
                };
                SourceError::Unavailable(format!(
                    "{} is gone: it kept crashing, so it is not started again until its pack changes on the \
                     line or the daemon restarts{why}",
                    self.named()
                ))
            }
            ProviderError::Unsupported { method } => {
                SourceError::Unsupported(format!("{} does not support `{method}`", self.named()))
            }
            ProviderError::Failed { message } => SourceError::Failed(message),
        }
    }
}

// ---- the registry -------------------------------------------------------------------------------------------------

/// What makes a provider the same one: the same source from the same folder of the cache, started with the same
/// settings and board block.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Identity {
    pack: String,
    provider: String,
    dir: PathBuf,
    /// [`Planned::digest`].
    digest: String,
}

/// A short text that is the same for the same value. Not kept: it only compares a start with the next look.
fn digest<T: serde::Serialize>(value: &T) -> String {
    let mut hasher = DefaultHasher::new();
    serde_json::to_string(value)
        .unwrap_or_default()
        .hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// A provider that started, and what it answered to `initialize`.
#[derive(Clone)]
struct Started {
    provider: Arc<SupervisedProvider>,
    init: InitializeResult,
    instance: u64,
    /// What the source's `roles` setting gets wrong against the kinds it declared ([`role_problems`]).
    problems: Vec<String>,
}

/// How many times a source may ask to be declared again (`source.redeclare`) in [`REDECLARE_WINDOW`]. A further ask
/// is dropped. Constants, not settings (ts-0313-vw).
pub const REDECLARE_LIMIT: usize = 3;
/// See [`REDECLARE_LIMIT`].
pub const REDECLARE_WINDOW: Duration = Duration::from_secs(10 * 60);

/// When a source's asks to be declared again were honoured, within the window. Kept by its slot, so it spans the
/// source's starts and ends with the slot: a change of the settings or the board block makes another slot.
#[derive(Default)]
struct Redeclares(VecDeque<Instant>);

impl Redeclares {
    /// Counts an ask made at `now`, or says it is one too many. A dropped ask is not counted.
    fn allow(&mut self, now: Instant) -> bool {
        while let Some(oldest) = self.0.front() {
            if now.saturating_duration_since(*oldest) < REDECLARE_WINDOW {
                break;
            }
            self.0.pop_front();
        }
        if self.0.len() >= REDECLARE_LIMIT {
            return false;
        }
        self.0.push_back(now);
        true
    }
}

/// What came of a source's ask to be declared again ([`Sources::restart_source`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redeclared {
    /// The provider was stopped: the next use starts a new one.
    Restarted,
    /// The start that asked was already replaced, so nothing was done.
    Replaced,
    /// The source asked too often: nothing was done and its provider keeps running.
    Dropped,
}

/// One source of one board, and its provider once it has started.
struct Slot {
    identity: Identity,
    started: Mutex<Option<Started>>,
    redeclares: Mutex<Redeclares>,
}

impl Slot {
    fn new(planned: &Planned) -> Slot {
        Slot {
            identity: Identity {
                pack: planned.pack.clone(),
                provider: planned.provider.clone(),
                dir: planned.dir.clone(),
                digest: planned.digest.clone(),
            },
            started: Mutex::new(None),
            redeclares: Mutex::new(Redeclares::default()),
        }
    }

    fn stop(&self) {
        if let Some(started) = locked(&self.started).take() {
            started.provider.stop();
        }
    }

    /// Stops the provider if it is the start `instance` and the source has not asked too often at `now`: one that was
    /// already replaced is left alone, and it does not count.
    fn redeclare(&self, instance: u64, now: Instant) -> Redeclared {
        // The lock is held through the stop, so a start waits for the old provider to end.
        let mut started = locked(&self.started);
        if started
            .as_ref()
            .is_none_or(|held| held.instance != instance)
        {
            return Redeclared::Replaced;
        }
        if !locked(&self.redeclares).allow(now) {
            return Redeclared::Dropped;
        }
        if let Some(held) = started.take() {
            held.provider.stop();
        }
        Redeclared::Restarted
    }
}

/// What a [`Sources`] is made of.
pub struct SourcesConfig {
    pub config: ConfigService,
    pub store: Arc<Store>,
    /// The folder the packs' data folders are made in: `<root>/<board>/<pack>` (0.7, Pack data).
    pub data_root: PathBuf,
    pub policy: SupervisorPolicy,
    /// The captured base environment, waiting for the first capture. `None` when there is none.
    pub base_env: Arc<dyn Fn() -> Option<BaseEnvironment> + Send + Sync>,
    /// Added to the environment of the git commands that read a checkout's remote ([`board_info`]).
    pub git_env: Vec<(String, String)>,
}

/// The sources of every board the daemon has been asked about.
pub struct Sources {
    config: SourcesConfig,
    boards: Mutex<BTreeMap<String, BTreeMap<String, Arc<Slot>>>>,
    /// The GitHub repository each board's `origin` named at the last source asked for ([`board_info`]), so a listing
    /// of the boards names it without another `git` call.
    origins: Mutex<BTreeMap<String, String>>,
    stopped: AtomicBool,
    /// The last number [`Source::instance`] gave.
    instances: AtomicU64,
}

impl Sources {
    pub fn new(config: SourcesConfig) -> Sources {
        Sources {
            config,
            boards: Mutex::new(BTreeMap::new()),
            origins: Mutex::new(BTreeMap::new()),
            stopped: AtomicBool::new(false),
            instances: AtomicU64::new(0),
        }
    }

    /// The source `name` of `board`. The scratch source needs no line. Any other is read from the board's line, and its
    /// provider is started if it is not running: the line must load, be trusted (a built-in pack needs no trust), and
    /// the source must be one of its own.
    pub fn source(
        &self,
        board: BoardRef,
        name: &str,
        tools: &OsStr,
    ) -> Result<Source, SourceError> {
        if self.stopped.load(Ordering::SeqCst) {
            return Err(SourceError::Unavailable(
                "the daemon is shutting down".to_string(),
            ));
        }
        if name == scratch::SOURCE {
            return Ok(Source {
                name: name.to_string(),
                pack: None,
                backing: Backing::Scratch(ScratchSource::new(self.config.store.clone(), board.id)),
                init: None,
                instance: 0,
            });
        }
        let current = self
            .config
            .config
            .lines()
            .for_sources(board, tools)
            .map_err(line_failed)?;
        let mut plan = plan(&current.line);
        // One read of the checkout's `origin` per request: the digests and a start both take it from here.
        let info = board_info(&current.line.board, board.root, &self.config.git_env);
        self.note_origin(board.id, info.origin.as_deref());
        self.digested(board, &current, &mut plan, &info);
        let slot = self.refresh(board.id, &current, &plan, name);
        if let Some(clash) = plan.clashes.iter().find(|clash| clash.name == name) {
            return Err(SourceError::Refused(clash.message()));
        }
        let planned = plan
            .sources
            .iter()
            .find(|planned| planned.name == name)
            .zip(slot)
            .ok_or_else(|| {
                SourceError::NoSource(format!(
                    "the board has no source `{name}`: its line `{}` has {}",
                    current.ref_name,
                    sources_text(&plan)
                ))
            })?;
        let (planned, slot) = planned;
        if planned.origin != PackOrigin::Builtin && !trusted(&current) {
            return Err(SourceError::Refused(untrusted_text(planned, &current)));
        }
        let started = self.start(board, &current, planned, &slot, &info)?;
        Ok(Source {
            name: name.to_string(),
            pack: Some(planned.pack.clone()),
            backing: Backing::Pack(started.provider),
            init: Some(started.init),
            instance: started.instance,
        })
    }

    /// Fills in each planned source's digest: what `start` would send it, which is the pack's settings through the
    /// layers (a secret is left out: reading one is the secret store's work, and a start does it) and the board block.
    /// A setting that cannot be read gives the digest of its error, so the same failure keeps the same digest.
    fn digested(&self, board: BoardRef, current: &SourceLine, plan: &mut Plan, info: &BoardInfo) {
        for planned in &mut plan.sources {
            let settings = self.config.config.pack_settings_without_secrets(
                board,
                &current.line,
                &planned.pack,
            );
            planned.digest = digest(&(settings, info));
        }
    }

    /// Brings the board's slots in step with its line: a slot stays while its source is the same pack folder and the
    /// line is trusted (or the pack is built in), and the others are stopped. Returns the slot for `name`.
    fn refresh(
        &self,
        board: &str,
        current: &SourceLine,
        plan: &Plan,
        name: &str,
    ) -> Option<Arc<Slot>> {
        let trusted = trusted(current);
        let mut stale: Vec<Arc<Slot>> = Vec::new();
        let wanted = {
            let mut boards = locked(&self.boards);
            let mut old = boards.remove(board).unwrap_or_default();
            let mut kept: BTreeMap<String, Arc<Slot>> = BTreeMap::new();
            for planned in &plan.sources {
                let fresh = Slot::new(planned);
                let allowed = planned.origin == PackOrigin::Builtin || trusted;
                match old.remove(&planned.name) {
                    Some(slot) if allowed && slot.identity == fresh.identity => {
                        kept.insert(planned.name.clone(), slot);
                    }
                    Some(slot) => {
                        stale.push(slot);
                        kept.insert(planned.name.clone(), Arc::new(fresh));
                    }
                    None => {
                        kept.insert(planned.name.clone(), Arc::new(fresh));
                    }
                }
            }
            stale.extend(old.into_values());
            let wanted = kept.get(name).cloned();
            boards.insert(board.to_string(), kept);
            wanted
        };
        // Stopping waits for the child to end, so it is done outside the registry's lock.
        for slot in stale {
            slot.stop();
        }
        wanted
    }

    fn start(
        &self,
        board: BoardRef,
        current: &SourceLine,
        planned: &Planned,
        slot: &Slot,
        info: &BoardInfo,
    ) -> Result<Started, SourceError> {
        let mut started = locked(&slot.started);
        if let Some(running) = started.as_ref() {
            return Ok(running.clone());
        }
        let described = format!("the source `{}` of pack `{}`", planned.name, planned.pack);
        let failed = |why: String| SourceError::Failed(format!("{described} did not start: {why}"));
        let pack = current
            .line
            .packs
            .iter()
            .find(|pack| pack.name == planned.pack)
            .ok_or_else(|| failed("the line no longer has its pack".to_string()))?;
        let launch = provider_launch(&current.context, pack, &planned.provider)
            .map_err(|error| failed(error.to_string()))?;
        let environment = (self.config.base_env)()
            .ok_or_else(|| failed("the daemon has no base environment yet".to_string()))?;
        // Not scrubbed (ts-0247-vb): a source's provider is the pack's code that talks to the person's own services
        // (GitHub, a tracker), so it needs the person's credentials; it is no agent's child.
        let launch = launch
            .with_env(environment.for_child(&EnvStrip::default(), &BTreeMap::new()))
            .with_pack_data(&self.config.data_root, board.id, &planned.pack)
            .map_err(|error| failed(error.to_string()))?;
        let config = self
            .config
            .config
            .pack_config(board, &current.line, &planned.pack)
            .map_err(failed)?;
        let provider = Arc::new(SupervisedProvider::new(
            format!("{} (source {})", planned.pack, planned.name),
            launch,
            self.config.policy,
        ));
        let init = InitializeParams {
            config,
            root: board.root.display().to_string(),
            board: Some(info.clone()),
        };
        let roles = init.config.get("roles").cloned();
        let declared = match provider.initialize(&init) {
            Ok(declared) => declared,
            Err(error) => {
                provider.stop();
                return Err(match error {
                    ProviderError::Failed { message } => SourceError::Failed(message),
                    other => failed(other.to_string()),
                });
            }
        };
        if self.stopped.load(Ordering::SeqCst) {
            provider.stop();
            return Err(SourceError::Unavailable(
                "the daemon is shutting down".to_string(),
            ));
        }
        let running = Started {
            provider,
            problems: role_problems(planned, roles.as_ref(), &declared),
            init: declared,
            instance: self.instances.fetch_add(1, Ordering::SeqCst) + 1,
        };
        *started = Some(running.clone());
        Ok(running)
    }

    fn note_origin(&self, board: &str, origin: Option<&str>) {
        let mut origins = locked(&self.origins);
        match origin {
            Some(origin) => origins.insert(board.to_string(), origin.to_string()),
            None => origins.remove(board),
        };
    }

    /// The `owner/name` of the GitHub repository the board's `origin` named when a source of it was last asked for.
    /// `None` when its `origin` is not on GitHub, or no source of the board has been asked for yet. It runs no `git`.
    pub fn github_origin(&self, board: &str) -> Option<String> {
        locked(&self.origins).get(board).cloned()
    }

    /// What the board's `roles` setting gets wrong against the planning source's kinds, one line each. Read from the
    /// providers that have started, so nothing is started to answer: a source that has not started has none yet.
    pub fn role_problems(&self, board: &str) -> Vec<String> {
        let slots: Vec<Arc<Slot>> = locked(&self.boards)
            .get(board)
            .map(|slots| slots.values().cloned().collect())
            .unwrap_or_default();
        let mut problems: Vec<String> = Vec::new();
        for slot in slots {
            if let Some(started) = locked(&slot.started).as_ref() {
                problems.extend(started.problems.iter().cloned());
            }
        }
        problems
    }

    /// What a board's line plans, with no provider started: the names of its sources besides `scratch`, and the
    /// board's `checkout_filter`. The corpus asks for each source by name, which starts it if the line allows.
    pub fn board_plan(&self, board: BoardRef, tools: &OsStr) -> Result<BoardPlan, SourceError> {
        let current = self
            .config
            .config
            .lines()
            .for_sources(board, tools)
            .map_err(line_failed)?;
        let planned = plan(&current.line).sources;
        Ok(BoardPlan {
            packs: planned
                .iter()
                .map(|source| (source.name.clone(), source.pack.clone()))
                .collect(),
            sources: planned.into_iter().map(|source| source.name).collect(),
            checkout_filter: current.line.board.checkout_filter.clone(),
        })
    }

    /// The workflow `name` (`<pack>/<workflow>`) as the packs of `board` declare it now. One of the built-in `collide`
    /// pack is read from the bundle alone, so a board whose own files do not load can still start it. One of any other
    /// pack comes from the line the checkout is on, and only while that line is trusted: a workflow says what runs.
    pub fn workflow(
        &self,
        board: BoardRef,
        name: &str,
        tools: &OsStr,
    ) -> Result<Workflow, SourceError> {
        let (pack_name, workflow) = name.rsplit_once('/').ok_or_else(|| {
            SourceError::Refused(format!(
                "the workflow `{name}` is not named as `<pack>/<workflow>`"
            ))
        })?;
        let lines = self.config.config.lines();
        let current = if pack_name == BUILTIN_WORKFLOWS {
            lines.for_defaults(tools)
        } else {
            lines.for_sources(board, tools)
        }
        .map_err(line_failed)?;
        let found = current
            .line
            .packs
            .iter()
            .find(|pack| pack.name == pack_name);
        let table = found.and_then(|pack| pack.manifest.workflows.get(workflow));
        let (Some(pack), Some(table)) = (found, table) else {
            let known: Vec<String> = current
                .line
                .packs
                .iter()
                .flat_map(|pack| {
                    pack.manifest
                        .workflows
                        .keys()
                        .map(move |workflow| format!("{}/{workflow}", pack.name))
                })
                .collect();
            return Err(SourceError::Refused(format!(
                "the workflow `{name}` is not known; the board has {}",
                known.join(", ")
            )));
        };
        if pack.origin != PackOrigin::Builtin && !trusted(&current) {
            return Err(SourceError::Refused(format!(
                "the line `{}` is not trusted, so the workflow `{name}` is not started: review it and trust it \
                 (`collide trust`)",
                current.ref_name
            )));
        }
        Ok(table.clone())
    }

    /// The manifest and on-disk directory of `pack_name` (e.g. `"collide"`), following the same trust rules as
    /// [`BoardSources::workflow`].
    pub fn pack_files(
        &self,
        board: BoardRef,
        pack_name: &str,
        tools: &OsStr,
    ) -> Result<(collide_core::pack::PackManifest, std::path::PathBuf), SourceError> {
        let lines = self.config.config.lines();
        let current = if pack_name == BUILTIN_WORKFLOWS {
            lines.for_defaults(tools)
        } else {
            lines.for_sources(board, tools)
        }
        .map_err(line_failed)?;
        let Some(pack) = current.line.packs.iter().find(|p| p.name == pack_name) else {
            return Err(SourceError::Refused(format!(
                "the pack `{pack_name}` is not loaded"
            )));
        };
        if pack.origin != PackOrigin::Builtin && !trusted(&current) {
            return Err(SourceError::Refused(format!(
                "the line `{}` is not trusted, so pack `{pack_name}` is not used: review it and trust it \
                 (`collide trust`)",
                current.ref_name
            )));
        }
        Ok((pack.manifest.clone(), pack.dir.clone()))
    }

    /// Every pack loaded for `board`: built-in packs always, and repository/dev packs only while the line is trusted.
    /// Falls back to built-in packs when the board's own files do not load.
    pub fn loaded_packs(
        &self,
        board: BoardRef,
        tools: &OsStr,
    ) -> Result<Vec<(String, collide_core::pack::PackManifest, std::path::PathBuf)>, SourceError>
    {
        let lines = self.config.config.lines();
        let current = lines
            .for_sources(board, tools)
            .or_else(|_| lines.for_defaults(tools))
            .map_err(line_failed)?;
        let line_trusted = trusted(&current);
        Ok(current
            .line
            .packs
            .iter()
            .filter(|pack| pack.origin == PackOrigin::Builtin || line_trusted)
            .map(|pack| (pack.name.clone(), pack.manifest.clone(), pack.dir.clone()))
            .collect())
    }

    /// Stops the providers of the pack a settings key belongs to (`<pack>.<setting>`), on `board` or, with `None`, on
    /// every board: a provider reads its settings and secrets at start, so the next call starts it with the new ones
    /// (ts-0113-ck). A key of no running pack stops nothing. The stopped provider's notifications end with it.
    pub fn stop_pack(&self, board: Option<&str>, key: &str) {
        let slots: Vec<Arc<Slot>> = {
            let boards = locked(&self.boards);
            boards
                .iter()
                .filter(|(id, _)| board.is_none_or(|only| only == id.as_str()))
                .flat_map(|(_, slots)| slots.values().cloned())
                .filter(|slot| {
                    key.strip_prefix(slot.identity.pack.as_str())
                        .is_some_and(|rest| rest.starts_with('.'))
                })
                .collect()
        };
        for slot in slots {
            slot.stop();
        }
    }

    /// Stops the provider of the source `name` of `board` if it is still the start `instance`, so the next use starts a
    /// new one, which declares again (`source.redeclare`). It is no crash, and a second ask for the same start does
    /// nothing. A source that asked more than [`REDECLARE_LIMIT`] times in [`REDECLARE_WINDOW`] (across its starts) is
    /// not stopped for the ask: it is [`Redeclared::Dropped`].
    pub fn restart_source(&self, board: &str, name: &str, instance: u64) -> Redeclared {
        let slot = locked(&self.boards)
            .get(board)
            .and_then(|slots| slots.get(name))
            .cloned();
        slot.map_or(Redeclared::Replaced, |slot| {
            slot.redeclare(instance, Instant::now())
        })
    }

    /// Stops the providers of `board` and forgets its slots, so the next source asked for starts from the root the
    /// board has then. A board that was located needs it: a provider began at the root the board had.
    pub fn stop_board(&self, board: &str) {
        let slots: Vec<Arc<Slot>> = locked(&self.boards)
            .remove(board)
            .map(|slots| slots.into_values().collect())
            .unwrap_or_default();
        for slot in slots {
            slot.stop();
        }
        locked(&self.origins).remove(board);
    }

    /// Stops every provider, and starts none after. The daemon's stop calls it: no child outlives the daemon.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let boards = std::mem::take(&mut *locked(&self.boards));
        for slot in boards.into_values().flat_map(BTreeMap::into_values) {
            slot.stop();
        }
    }
}

/// What a board's line plans for the corpus: its sources, and which checkouts are not the board's.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardPlan {
    pub sources: Vec<String>,
    /// The pack that provides each of `sources`, by source name.
    pub packs: BTreeMap<String, String>,
    pub checkout_filter: CheckoutFilter,
}

fn trusted(current: &SourceLine) -> bool {
    matches!(current.trust, TrustState::Trusted { .. })
}

fn untrusted_text(planned: &Planned, current: &SourceLine) -> String {
    let hash = match &current.trust {
        TrustState::Trusted { hash } | TrustState::Untrusted { hash } => hash.as_str(),
    };
    let mut text = format!(
        "the line `{}` is not trusted, so the source `{}` of pack `{}` is not started: \
         review it and trust it (`collide trust`); its hash is {hash}",
        current.ref_name, planned.name, planned.pack
    );
    for problem in &current.problems {
        text.push_str(&format!("; {problem}"));
    }
    text
}

fn sources_text(plan: &Plan) -> String {
    let names: Vec<&str> = plan
        .sources
        .iter()
        .map(|planned| planned.name.as_str())
        .collect();
    if names.is_empty() {
        "no sources besides `scratch`".to_string()
    } else {
        format!("`scratch` and {}", names.join(", "))
    }
}

fn line_failed(error: LineError) -> SourceError {
    match error {
        LineError::Refused(message) => SourceError::Refused(format!(
            "the board's line does not load, so its sources are not started: {message}"
        )),
        LineError::NotFound(message) | LineError::Invalid(message) | LineError::Failed(message) => {
            SourceError::Failed(message)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_may_ask_three_times_in_ten_minutes_and_the_fourth_is_not_allowed() {
        let start = Instant::now();
        let mut asks = Redeclares::default();

        let allowed: Vec<bool> = (0..5)
            .map(|minute| asks.allow(start + Duration::from_secs(minute * 60)))
            .collect();

        assert_eq!(allowed, [true, true, true, false, false]);
    }

    #[test]
    fn an_ask_is_allowed_again_when_the_oldest_honoured_ask_is_ten_minutes_old() {
        let start = Instant::now();
        let mut asks = Redeclares::default();
        for _ in 0..3 {
            assert!(asks.allow(start));
        }

        assert!(!asks.allow(start + REDECLARE_WINDOW - Duration::from_secs(1)));
        assert!(asks.allow(start + REDECLARE_WINDOW));
    }
}
