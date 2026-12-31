//! The menu bar icon's model, menu builder, notification text builder, and window lifecycle rules (0.9, 0.11;
//! ts-0415-he), as plain code with no Tauri type so tests need no runtime or window. [`crate::run`] builds the tray
//! icon and wires its events and background refresh loop.
//!
//! Privacy rules (0.9, 0.11):
//! - Notifications and the menu bar use Collide's own words: the board, workflow, run id, and kind of item.
//! - Task titles (from `QueueItem::title` or `RunTaskRef::title`) appear only when `show_task_titles` is `true`; it
//!   defaults to `false`.
//! - No approve or deny action lives in the menu or a notification; clicking an item only opens it.
//! - Notifications are strictly opt-in (`NotificationConfig::default().enabled == false`).

use collide_core::owner::queue::{CacheWindow, QueueItem, QueueKind};
use collide_core::owner::run::RunSummary;
use collide_host::atomic_write::write_atomically;
use collide_host::notifications::{
    DispatchOutcome, NotificationConfig, NotificationDispatcher, NotificationEvent,
    NotificationEventKind,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The id of the tray icon.
pub const TRAY_ID: &str = "collide-tray";

/// The menu item id that opens or focuses the main window.
pub const OPEN_WINDOW_ID: &str = "tray:open";

/// The menu item id prefix for opening a Queue item. Followed by the Queue item's id.
pub const OPEN_ITEM_PREFIX: &str = "tray:open-item:";

/// The menu item id prefix for stopping a live run. Followed by the run's id.
pub const STOP_RUN_PREFIX: &str = "tray:stop-run:";

/// The tray menu item id that quits the app.
pub const QUIT_ID: &str = "tray:quit";

/// The app menu item id (and Cmd+Q accelerator) that quits the app explicitly, distinct from closing the window.
pub const APP_QUIT_ID: &str = "app:quit";

/// The event emitted to an already-open webview when the tray asks it to focus a Queue item or run.
/// `app/src/owner/client.ts` has the same name; a test keeps the two equal.
pub const OPEN_ITEM_EVENT: &str = "shell.open_item";

/// The URL hash keys used when reopening a destroyed window so the target survives initial page load without a race.
pub const OPEN_ITEM_HASH_KEY: &str = "open_item";
pub const OPEN_RUN_HASH_KEY: &str = "open_run";

/// Below 10 minutes remaining, mark the cache as expiring (matches `app/src/loop/CacheCountdown.tsx`).
pub const CACHE_EXPIRING_SECS: u64 = 600;

/// Maximum Queue items shown directly in the tray menu before summarizing the remainder.
pub const MAX_MENU_ITEMS: usize = 10;

/// Maximum live runs shown in the tray menu's stop section.
pub const MAX_MENU_RUNS: usize = 10;

/// Maximum characters of an opted-in task title kept in a menu label or notification body.
const MAX_TITLE_CHARS: usize = 72;

/// File name under the daemon root holding persisted opt-in notification preferences.
pub const NOTIFICATIONS_FILE: &str = "notifications.json";

/// State used to render the tray icon badge, tooltip, and menu.
#[derive(Debug, Clone, Default)]
pub struct TraySnapshot {
    pub queue: Vec<QueueItem>,
    pub live_runs: Vec<RunSummary>,
    pub show_task_titles: bool,
}

/// One clickable entry in the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuEntry {
    pub id: String,
    pub label: String,
}

/// Pure representation of the tray icon and its menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuModel {
    /// Text shown beside the menu bar icon (empty when Queue is empty and no cache is warm).
    pub badge: String,
    /// Hover tooltip summarizing Queue count and nearest cache countdown.
    pub tooltip: String,
    /// Disabled status line at the top of the menu summarizing the Queue count.
    pub status_line: String,
    /// Disabled status line summarizing the nearest cache countdown.
    pub cache_line: String,
    /// Clickable Queue items (open only — never approve or deny).
    pub items: Vec<TrayMenuEntry>,
    /// Queue items not shown individually because of [`MAX_MENU_ITEMS`].
    pub hidden_items: usize,
    /// Clickable live runs to stop.
    pub runs: Vec<TrayMenuEntry>,
    /// Live runs not shown individually because of [`MAX_MENU_RUNS`].
    pub hidden_runs: usize,
}

/// Action parsed from a tray menu event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    OpenWindow,
    OpenItem(String),
    StopRun(String),
    Quit,
}

/// Parses a tray menu item id into a [`TrayAction`], returning `None` for unrelated menu ids.
pub fn parse_tray_action(id: &str) -> Option<TrayAction> {
    if id == OPEN_WINDOW_ID {
        return Some(TrayAction::OpenWindow);
    }
    if id == QUIT_ID || id == APP_QUIT_ID {
        return Some(TrayAction::Quit);
    }
    if let Some(item) = id.strip_prefix(OPEN_ITEM_PREFIX)
        && !item.is_empty()
    {
        return Some(TrayAction::OpenItem(item.to_string()));
    }
    if let Some(run) = id.strip_prefix(STOP_RUN_PREFIX)
        && !run.is_empty()
    {
        return Some(TrayAction::StopRun(run.to_string()));
    }
    None
}

/// Whether `ExitRequested` should be prevented so closing the window keeps Collide alive in the menu bar.
/// Explicit `app.exit(code)` supplies `Some(code)` and proceeds; closing the last window supplies `None`.
pub fn should_prevent_exit(code: Option<i32>) -> bool {
    code.is_none()
}

/// Whether the macOS activation policy should switch to `Accessory` (hidden from the Dock while only the tray lives).
pub fn should_use_accessory_policy(has_main_window: bool) -> bool {
    !has_main_window
}

/// Builds the fragment (`#...`) passed to a freshly recreated main window so it opens directly to the requested item
/// or run without racing the event channel.
pub fn open_window_hash(item: Option<&str>, run: Option<&str>) -> String {
    let mut parts = Vec::new();
    if let Some(item) = item.filter(|s| !s.is_empty()) {
        parts.push(format!("{OPEN_ITEM_HASH_KEY}={}", encode_query(item)));
    }
    if let Some(run) = run.filter(|s| !s.is_empty()) {
        parts.push(format!("{OPEN_RUN_HASH_KEY}={}", encode_query(run)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("#{}", parts.join("&"))
    }
}

/// Percent-encodes a URL fragment query value so arbitrary ids cannot break query parsing.
fn encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Collide's own words for each Queue item kind.
pub fn queue_kind_label(kind: QueueKind) -> &'static str {
    match kind {
        QueueKind::Permission => "Permission request",
        QueueKind::AskHuman => "Question from run",
        QueueKind::HumanPhase => "Human phase",
        QueueKind::BudgetExceeded => "Budget exceeded",
        QueueKind::UsageLimit => "Usage limit",
        QueueKind::BlockedPrompt => "Blocked prompt",
        QueueKind::BudgetWarning => "Budget warning",
        QueueKind::Unverified => "Unverified gate",
        QueueKind::FailedGate => "Failed gate",
        QueueKind::Conflict => "Conflict",
        QueueKind::Acknowledge => "Acknowledgement",
        QueueKind::ObserverDisabled => "Observer disabled",
        QueueKind::Review => "Ready to review",
        QueueKind::OutcomeUnknown => "Outcome unknown",
        QueueKind::DiskFull => "Disk full",
        QueueKind::Question => "Open question",
        QueueKind::AgentSetup => "Agent setup",
        QueueKind::Confirmation => "Confirmation",
        QueueKind::NetworkHost => "Network host",
        QueueKind::SourceCheck => "Source check",
        QueueKind::StatusCheck => "Status check",
        QueueKind::QuestionsKeep => "Where to keep questions",
        QueueKind::UpNextPaused => "Up next paused",
    }
}

/// Maps a Queue item kind to the notification event category used for opt-in filtering.
pub fn notification_kind_for_queue(kind: QueueKind) -> NotificationEventKind {
    match kind {
        QueueKind::Review => NotificationEventKind::ReadyToReview,
        QueueKind::BudgetExceeded | QueueKind::BudgetWarning | QueueKind::UsageLimit => {
            NotificationEventKind::BudgetCapHit
        }
        QueueKind::FailedGate
        | QueueKind::OutcomeUnknown
        | QueueKind::AgentSetup
        | QueueKind::DiskFull => NotificationEventKind::RunFailed,
        QueueKind::Permission
        | QueueKind::AskHuman
        | QueueKind::HumanPhase
        | QueueKind::BlockedPrompt
        | QueueKind::Unverified
        | QueueKind::Conflict
        | QueueKind::Acknowledge
        | QueueKind::ObserverDisabled
        | QueueKind::Question
        | QueueKind::Confirmation
        | QueueKind::NetworkHost
        | QueueKind::SourceCheck
        | QueueKind::StatusCheck
        | QueueKind::QuestionsKeep
        | QueueKind::UpNextPaused => NotificationEventKind::NeedsHumanInput,
    }
}

/// Returns the cache window closest to going cold across all Queue items, preferring active warm countdowns
/// (`warm_secs_left > 0`) over already-cold (`0`) ones.
pub fn nearest_cache_window(items: &[QueueItem]) -> Option<&CacheWindow> {
    let mut cold: Option<&CacheWindow> = None;
    let mut warmest_soon: Option<&CacheWindow> = None;
    for cache in items.iter().filter_map(|item| item.cache.as_ref()) {
        if cache.warm_secs_left == 0 {
            if cold.is_none() {
                cold = Some(cache);
            }
        } else if warmest_soon.is_none_or(|best| cache.warm_secs_left < best.warm_secs_left) {
            warmest_soon = Some(cache);
        }
    }
    warmest_soon.or(cold)
}

/// Short countdown text for the menu bar title next to the icon.
pub fn format_cache_short(cache: Option<&CacheWindow>) -> Option<String> {
    let secs = cache?.warm_secs_left;
    if secs == 0 {
        Some("cold".to_string())
    } else if secs < 60 {
        Some("<1m".to_string())
    } else {
        let mins = secs.div_ceil(60);
        Some(format!("{mins}m"))
    }
}

/// Longer countdown text for the tray menu header and tooltip.
pub fn format_cache_line(cache: Option<&CacheWindow>) -> String {
    let Some(cache) = cache else {
        return "Cache: none".to_string();
    };
    let secs = cache.warm_secs_left;
    if secs == 0 {
        "Cache: cold".to_string()
    } else if secs < CACHE_EXPIRING_SECS {
        let mins = secs.div_ceil(60).max(1);
        format!("Cache: expiring · {mins}m left")
    } else {
        let mins = secs.div_ceil(60).max(1);
        format!("Cache: warm · {mins}m left")
    }
}

/// Menu bar icon title showing the Queue's count and nearest cache countdown.
pub fn format_tray_badge(queue_count: usize, nearest_cache: Option<&CacheWindow>) -> String {
    let short = format_cache_short(nearest_cache);
    match (queue_count, short) {
        (0, None) => String::new(),
        (0, Some(cache)) => cache,
        (count, None) => count.to_string(),
        (count, Some(cache)) => format!("{count} · {cache}"),
    }
}

/// Strips control characters, collapses whitespace, and bounds length for opted-in task titles.
fn sanitize_title(raw: &str) -> Option<String> {
    let mut cleaned = String::new();
    let mut last_space = false;
    for ch in raw.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !cleaned.is_empty() && !last_space {
                cleaned.push(' ');
                last_space = true;
            }
        } else {
            cleaned.push(ch);
            last_space = false;
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut out = String::new();
    for (idx, ch) in trimmed.chars().enumerate() {
        if idx >= MAX_TITLE_CHARS {
            out.push('\u{2026}');
            break;
        }
        out.push(ch);
    }
    Some(out)
}

/// Extracts an opted-in task title from the run (preferred) or Queue item. Never called when `show_task_titles` is
/// `false`.
fn opted_in_title(item: &QueueItem, run: Option<&RunSummary>) -> Option<String> {
    if let Some(run) = run {
        for task in &run.tasks {
            if let Some(title) = task.title.as_deref().and_then(sanitize_title) {
                return Some(title);
            }
        }
    }
    sanitize_title(&item.title)
}

/// Collide's own identifying words for a Queue item: kind, board, workflow, and run id. Never reads `item.title`,
/// `run.tasks[*].title`, permission arguments, or task detail.
fn collide_words_for_item(item: &QueueItem, run: Option<&RunSummary>) -> String {
    let kind = queue_kind_label(item.kind);
    let mut context = Vec::new();
    if let Some(run) = run {
        if let Some(board) = run.board.as_deref().filter(|s| !s.is_empty()) {
            context.push(board);
        }
        if !run.workflow.is_empty() {
            context.push(run.workflow.as_str());
        }
        context.push(run.id.as_str());
    } else if let Some(run_id) = item.run.as_deref().filter(|s| !s.is_empty()) {
        context.push(run_id);
    }
    if context.is_empty() {
        kind.to_string()
    } else {
        format!("{kind} · {}", context.join(" · "))
    }
}

/// Builds the display text for a Queue item menu entry or notification body.
pub fn format_item_text(
    item: &QueueItem,
    run: Option<&RunSummary>,
    show_task_titles: bool,
) -> String {
    let base = collide_words_for_item(item, run);
    if !show_task_titles {
        return base;
    }
    match opted_in_title(item, run) {
        Some(title) => format!("{base} — {title}"),
        None => base,
    }
}

/// Builds the display text for a live run stop menu entry using Collide's own words unless task titles are opted in.
pub fn format_run_stop_label(run: &RunSummary, show_task_titles: bool) -> String {
    let mut parts = Vec::new();
    if let Some(board) = run.board.as_deref().filter(|s| !s.is_empty()) {
        parts.push(board);
    }
    if !run.workflow.is_empty() {
        parts.push(run.workflow.as_str());
    }
    parts.push(run.id.as_str());
    let base = format!("Stop {}", parts.join(" · "));
    if !show_task_titles {
        return base;
    }
    match run
        .tasks
        .iter()
        .find_map(|task| task.title.as_deref().and_then(sanitize_title))
    {
        Some(title) => format!("{base} — {title}"),
        None => base,
    }
}

/// Finds the run matching a Queue item, if present.
pub fn find_run_for_item<'a>(
    item: &QueueItem,
    runs: &'a [RunSummary],
) -> Option<&'a RunSummary> {
    let run_id = item.run.as_deref()?;
    runs.iter().find(|run| run.id == run_id)
}

/// Builds the complete pure model of the tray icon and menu from the current Queue and live runs.
pub fn build_tray_menu(snapshot: &TraySnapshot) -> TrayMenuModel {
    let nearest = nearest_cache_window(&snapshot.queue);
    let count = snapshot.queue.len();
    let badge = format_tray_badge(count, nearest);
    let status_line = match count {
        0 => "Queue: empty".to_string(),
        1 => "Queue: 1 waiting".to_string(),
        n => format!("Queue: {n} waiting"),
    };
    let cache_line = format_cache_line(nearest);
    let tooltip = if count == 0 && nearest.is_none() {
        "Collide — Queue empty".to_string()
    } else if nearest.is_none() {
        format!("Collide — {count} waiting")
    } else {
        format!("Collide — {count} waiting · {cache_line}")
    };

    let mut items = Vec::new();
    for item in snapshot.queue.iter().take(MAX_MENU_ITEMS) {
        let run = find_run_for_item(item, &snapshot.live_runs);
        let label = format!("Open: {}", format_item_text(item, run, snapshot.show_task_titles));
        items.push(TrayMenuEntry {
            id: format!("{OPEN_ITEM_PREFIX}{}", item.id),
            label,
        });
    }
    let hidden_items = snapshot.queue.len().saturating_sub(MAX_MENU_ITEMS);

    let mut runs = Vec::new();
    for run in snapshot.live_runs.iter().take(MAX_MENU_RUNS) {
        runs.push(TrayMenuEntry {
            id: format!("{STOP_RUN_PREFIX}{}", run.id),
            label: format_run_stop_label(run, snapshot.show_task_titles),
        });
    }
    let hidden_runs = snapshot.live_runs.len().saturating_sub(MAX_MENU_RUNS);

    TrayMenuModel {
        badge,
        tooltip,
        status_line,
        cache_line,
        items,
        hidden_items,
        runs,
        hidden_runs,
    }
}

/// Builds a [`NotificationEvent`] for a newly added Queue item. Holds no task text while `show_task_titles` is
/// `false`.
pub fn build_queue_notification(
    item: &QueueItem,
    run: Option<&RunSummary>,
    show_task_titles: bool,
    timestamp_ms: u64,
) -> NotificationEvent {
    let mut body = format_item_text(item, run, show_task_titles);
    if let Some(cache) = item.cache.as_ref() {
        body.push_str(&format!(" · {}", format_cache_line(Some(cache))));
    }
    NotificationEvent {
        kind: notification_kind_for_queue(item.kind),
        dedup_key: format!("queue:{}", item.id),
        title: "Collide".to_string(),
        body,
        run_id: item.run.clone(),
        queue_item_id: Some(item.id.clone()),
        timestamp_ms,
    }
}

/// Builds a [`NotificationEvent`] when a Queue item's prompt cache is warm and under [`CACHE_EXPIRING_SECS`].
pub fn build_cache_expiring_notification(
    item: &QueueItem,
    run: Option<&RunSummary>,
    show_task_titles: bool,
    timestamp_ms: u64,
) -> Option<NotificationEvent> {
    let cache = item.cache.as_ref()?;
    if cache.warm_secs_left == 0 || cache.warm_secs_left >= CACHE_EXPIRING_SECS {
        return None;
    }
    let body = format!(
        "{} · {}",
        format_item_text(item, run, show_task_titles),
        format_cache_line(Some(cache))
    );
    Some(NotificationEvent {
        kind: NotificationEventKind::CacheExpiring,
        dedup_key: format!("cache_expiring:{}", item.id),
        title: "Collide".to_string(),
        body,
        run_id: item.run.clone(),
        queue_item_id: Some(item.id.clone()),
        timestamp_ms,
    })
}

/// Tracks seen Queue items and forwards new items and expiring caches to [`NotificationDispatcher`].
///
/// The first snapshot seeds `seen_items` and `notified_expiring` without dispatching so launching Collide does not
/// flood old items or already-expiring caches; later snapshots dispatch only items not seen before, and at most one
/// `CacheExpiring` notification per item per expiring episode.
pub struct QueueNotifier {
    dispatcher: Arc<NotificationDispatcher>,
    seeded: bool,
    seen_items: BTreeSet<String>,
    notified_expiring: BTreeSet<String>,
}

impl QueueNotifier {
    pub fn new(dispatcher: Arc<NotificationDispatcher>) -> Self {
        Self {
            dispatcher,
            seeded: false,
            seen_items: BTreeSet::new(),
            notified_expiring: BTreeSet::new(),
        }
    }

    pub fn config(&self) -> NotificationConfig {
        self.dispatcher.config()
    }

    /// Processes a Queue snapshot and returns the dispatch outcome for every notification evaluated.
    pub fn on_snapshot(
        &mut self,
        queue: &[QueueItem],
        runs: &[RunSummary],
        now_ms: u64,
    ) -> Vec<DispatchOutcome> {
        let current_ids: BTreeSet<String> = queue.iter().map(|item| item.id.clone()).collect();
        let current_expiring: BTreeSet<String> = queue
            .iter()
            .filter(|item| {
                item.cache
                    .as_ref()
                    .is_some_and(|c| c.warm_secs_left > 0 && c.warm_secs_left < CACHE_EXPIRING_SECS)
            })
            .map(|item| item.id.clone())
            .collect();
        if !self.seeded {
            self.seeded = true;
            self.seen_items = current_ids;
            self.notified_expiring = current_expiring;
            return Vec::new();
        }
        self.notified_expiring
            .retain(|id| current_expiring.contains(id));
        let cfg = self.dispatcher.config();
        let mut outcomes = Vec::new();
        for item in queue {
            let run = find_run_for_item(item, runs);
            if !self.seen_items.contains(&item.id) {
                let event = build_queue_notification(item, run, cfg.show_task_titles, now_ms);
                outcomes.push(self.dispatcher.dispatch(event));
            }
            if !self.notified_expiring.contains(&item.id)
                && let Some(event) =
                    build_cache_expiring_notification(item, run, cfg.show_task_titles, now_ms)
            {
                let outcome = self.dispatcher.dispatch(event);
                if !matches!(
                    outcome,
                    DispatchOutcome::Disabled | DispatchOutcome::Filtered
                ) {
                    self.notified_expiring.insert(item.id.clone());
                }
                outcomes.push(outcome);
            }
        }
        self.seen_items = current_ids;
        outcomes
    }
}

/// Reads persisted notification preferences from `path`. Returns [`NotificationConfig::default()`] (opt-in off,
/// `show_task_titles: false`) if the file is missing or unreadable.
pub fn load_notification_config(path: &Path) -> NotificationConfig {
    let Ok(bytes) = std::fs::read(path) else {
        return NotificationConfig::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Persists notification preferences atomically to `path`.
pub fn save_notification_config(path: &Path, config: &NotificationConfig) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or_else(|| "notification config path has no parent folder".to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "notification config path has no valid file name".to_string())?;
    let bytes = serde_json::to_vec_pretty(config)
        .map_err(|err| format!("could not encode notification config: {err}"))?;
    std::fs::create_dir_all(dir)
        .map_err(|err| format!("could not create notification config folder: {err}"))?;
    write_atomically(dir, name, &bytes, 0o600, |file| file).map_err(|err| err.to_string())
}

/// Path of the persisted notification preferences file under `daemon_root`.
pub fn notification_config_path(daemon_root: &Path) -> PathBuf {
    daemon_root.join(NOTIFICATIONS_FILE)
}
