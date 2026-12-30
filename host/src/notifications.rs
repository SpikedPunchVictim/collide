//! Optional, cross-OS notifications and outbound webhooks (ts-0332-mz).
//!
//! - Strictly **opt-in** (`NotificationConfig::default().enabled == false`): silent with zero prompts when disabled.
//! - Defined behind an OS-agnostic [`Notifier`] trait with a macOS backend first and pluggable Linux (`notify-send` /
//!   D-Bus) and Windows (Toast) backends behind the same interface.
//! - Supports per-event filtering, deduplication within a configurable cooldown window, and non-blocking outbound
//!   JSON webhooks (with optional secret header) whose failures are logged and never block daemon transitions.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::thread;

/// Default deduplication cooldown window in milliseconds (60 seconds).
pub const DEFAULT_DEDUP_WINDOW_MS: u64 = 60_000;

/// Events eligible for optional notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationEventKind {
    NeedsHumanInput,
    CacheExpiring,
    BudgetCapHit,
    ReadyToReview,
    RunFailed,
}

impl NotificationEventKind {
    pub const ALL: [NotificationEventKind; 5] = [
        NotificationEventKind::NeedsHumanInput,
        NotificationEventKind::CacheExpiring,
        NotificationEventKind::BudgetCapHit,
        NotificationEventKind::ReadyToReview,
        NotificationEventKind::RunFailed,
    ];
}

/// Structured notification payload delivered to native OS notifiers and webhooks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationEvent {
    pub kind: NotificationEventKind,
    /// Stable key used for deduplication (e.g. `run-1:review`, `run-1:cache_expiring`).
    pub dedup_key: String,
    pub title: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_item_id: Option<String>,
    pub timestamp_ms: u64,
}

/// Optional outbound webhook destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookConfig {
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_value: Option<String>,
}

/// User notification preferences. Disabled by default (`enabled: false`) so notifications are strictly optional.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationConfig {
    /// Master switch. When `false`, neither native OS notifications nor webhooks fire.
    pub enabled: bool,
    /// Whether to deliver OS-native desktop notifications when `enabled` is true.
    pub os_native: bool,
    /// Whether task titles may appear in notification and menu-bar text. Off by default (0.9, 0.11).
    #[serde(default)]
    pub show_task_titles: bool,
    /// Event kinds that trigger notifications.
    pub events: BTreeSet<NotificationEventKind>,
    /// Optional outbound JSON webhook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook: Option<WebhookConfig>,
}

impl Default for NotificationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            os_native: true,
            show_task_titles: false,
            events: NotificationEventKind::ALL.into_iter().collect(),
            webhook: None,
        }
    }
}

/// OS-agnostic desktop notification backend.
pub trait Notifier: Send + Sync {
    /// Human-readable backend name (`macos`, `linux`, `windows`, `mock`, etc.).
    fn platform_name(&self) -> &'static str;

    /// Delivers one desktop notification.
    fn notify(&self, event: &NotificationEvent) -> Result<(), String>;
}

/// Outbound webhook transport, abstracted so tests use a mock without real network traffic.
pub trait WebhookSender: Send + Sync {
    fn post_json(&self, webhook: &WebhookConfig, event: &NotificationEvent) -> Result<(), String>;
}

/// Native OS notifier supporting macOS first, with Linux and Windows hooks behind the same trait.
pub struct OsNotifier;

impl Notifier for OsNotifier {
    fn platform_name(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "macos"
        }
        #[cfg(target_os = "linux")]
        {
            "linux"
        }
        #[cfg(target_os = "windows")]
        {
            "windows"
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            "unsupported"
        }
    }

    fn notify(&self, event: &NotificationEvent) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        {
            let script = macos_osascript_command(&event.title, &event.body);
            let status = std::process::Command::new("/usr/bin/osascript")
                .args(["-e", &script])
                .status()
                .map_err(|e| format!("failed to run osascript: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("osascript exited with status {status}"))
            }
        }
        #[cfg(target_os = "linux")]
        {
            let status = std::process::Command::new("notify-send")
                .args(["--app-name=Collide", &event.title, &event.body])
                .status()
                .map_err(|e| format!("failed to run notify-send: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("notify-send exited with status {status}"))
            }
        }
        #[cfg(target_os = "windows")]
        {
            // Placeholder hook for WinRT Toast notifications when Windows host target lands.
            let _ = event;
            Err("Windows Toast notification backend is not enabled in this build yet".to_string())
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
        {
            let _ = event;
            Err("native desktop notifications are not supported on this OS".to_string())
        }
    }
}

/// Escapes title and body for macOS AppleScript `display notification`, stripping control chars so untrusted text
/// cannot inject AppleScript statements.
pub fn macos_osascript_command(title: &str, body: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_control() || *c == ' ')
            .flat_map(|c| match c {
                '\\' => vec!['\\', '\\'],
                '"' => vec!['\\', '"'],
                other => vec![other],
            })
            .collect()
    };
    format!(
        "display notification \"{}\" with title \"{}\"",
        clean(body),
        clean(title)
    )
}

/// Outcome of a [`NotificationDispatcher::dispatch`] call (useful for telemetry and tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchOutcome {
    /// Master toggle is off (`enabled == false`).
    Disabled,
    /// Event kind is not enabled in config.
    Filtered,
    /// Same `dedup_key` was already dispatched within the dedup window.
    Deduplicated,
    /// Dispatched to active channels (OS native and/or async webhook).
    Dispatched,
}

/// Coordinates opt-in gating, event filtering, deduplication, OS-native delivery, and non-blocking webhooks.
pub struct NotificationDispatcher {
    config: Mutex<NotificationConfig>,
    notifier: Arc<dyn Notifier>,
    webhook: Option<Arc<dyn WebhookSender>>,
    dedup_window_ms: u64,
    seen: Mutex<HashMap<String, u64>>,
    log: Arc<dyn Fn(&str) + Send + Sync>,
}

impl NotificationDispatcher {
    pub fn new(
        config: NotificationConfig,
        notifier: Arc<dyn Notifier>,
        webhook: Option<Arc<dyn WebhookSender>>,
        log: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> Self {
        Self {
            config: Mutex::new(config),
            notifier,
            webhook,
            dedup_window_ms: DEFAULT_DEDUP_WINDOW_MS,
            seen: Mutex::new(HashMap::new()),
            log,
        }
    }

    pub fn with_dedup_window_ms(mut self, window_ms: u64) -> Self {
        self.dedup_window_ms = window_ms;
        self
    }

    pub fn update_config(&self, config: NotificationConfig) {
        *self.config.lock().unwrap_or_else(|e| e.into_inner()) = config;
    }

    pub fn config(&self) -> NotificationConfig {
        self.config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Evaluates opt-in gating, filtering, and dedup, then delivers to enabled channels without blocking on webhooks.
    pub fn dispatch(&self, event: NotificationEvent) -> DispatchOutcome {
        let cfg = self.config();
        if !cfg.enabled {
            return DispatchOutcome::Disabled;
        }
        if !cfg.events.contains(&event.kind) {
            return DispatchOutcome::Filtered;
        }
        {
            let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(&prev_ms) = seen.get(&event.dedup_key)
                && event.timestamp_ms.saturating_sub(prev_ms) < self.dedup_window_ms
            {
                return DispatchOutcome::Deduplicated;
            }
            seen.insert(event.dedup_key.clone(), event.timestamp_ms);
        }

        if cfg.os_native
            && let Err(err) = self.notifier.notify(&event)
        {
            (self.log)(&format!(
                "notification ({}) failed: {err}",
                self.notifier.platform_name()
            ));
        }

        if let (Some(wh_cfg), Some(sender)) = (cfg.webhook, self.webhook.clone()) {
            let log = self.log.clone();
            let ev = event;
            // Fire webhook on a detached thread so network latency or failures never stall daemon state transitions.
            let _ = thread::Builder::new()
                .name("collide-webhook".to_string())
                .spawn(move || {
                    if let Err(err) = sender.post_json(&wh_cfg, &ev) {
                        log(&format!(
                            "webhook notification to {} failed: {err}",
                            wh_cfg.url
                        ));
                    }
                });
        }

        DispatchOutcome::Dispatched
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    struct MockNotifier {
        sent: Mutex<Vec<NotificationEvent>>,
    }

    impl MockNotifier {
        fn new() -> Self {
            Self {
                sent: Mutex::new(Vec::new()),
            }
        }
        fn count(&self) -> usize {
            self.sent.lock().unwrap().len()
        }
    }

    impl Notifier for MockNotifier {
        fn platform_name(&self) -> &'static str {
            "mock"
        }
        fn notify(&self, event: &NotificationEvent) -> Result<(), String> {
            self.sent.lock().unwrap().push(event.clone());
            Ok(())
        }
    }

    struct FailingWebhook {
        tx: Mutex<Option<mpsc::Sender<String>>>,
    }

    impl WebhookSender for FailingWebhook {
        fn post_json(
            &self,
            webhook: &WebhookConfig,
            event: &NotificationEvent,
        ) -> Result<(), String> {
            if let Some(tx) = self.tx.lock().unwrap().take() {
                let _ = tx.send(format!("{}:{}", webhook.url, event.dedup_key));
            }
            Err("simulated 503".to_string())
        }
    }

    fn sample_event(kind: NotificationEventKind, key: &str, ts: u64) -> NotificationEvent {
        NotificationEvent {
            kind,
            dedup_key: key.to_string(),
            title: "Collide".to_string(),
            body: "Run ready to review".to_string(),
            run_id: Some("run-1".to_string()),
            queue_item_id: Some("run-1-review".to_string()),
            timestamp_ms: ts,
        }
    }

    #[test]
    fn disabled_by_default_and_completely_silent_when_off() {
        let cfg = NotificationConfig::default();
        assert!(!cfg.enabled);
        assert!(!cfg.show_task_titles);
        let mock = Arc::new(MockNotifier::new());
        let dispatcher = NotificationDispatcher::new(cfg, mock.clone(), None, Arc::new(|_| {}));

        let outcome = dispatcher.dispatch(sample_event(
            NotificationEventKind::ReadyToReview,
            "run-1:review",
            10_000,
        ));
        assert_eq!(outcome, DispatchOutcome::Disabled);
        assert_eq!(mock.count(), 0);
    }

    #[test]
    fn filters_events_and_deduplicates_within_cooldown_window() {
        let cfg = NotificationConfig {
            enabled: true,
            events: BTreeSet::from([NotificationEventKind::ReadyToReview]),
            ..Default::default()
        };
        let mock = Arc::new(MockNotifier::new());
        let dispatcher = NotificationDispatcher::new(cfg, mock.clone(), None, Arc::new(|_| {}))
            .with_dedup_window_ms(30_000);

        // Unselected event is filtered.
        assert_eq!(
            dispatcher.dispatch(sample_event(
                NotificationEventKind::RunFailed,
                "run-1:fail",
                1_000
            )),
            DispatchOutcome::Filtered
        );
        assert_eq!(mock.count(), 0);

        // First matching event fires.
        assert_eq!(
            dispatcher.dispatch(sample_event(
                NotificationEventKind::ReadyToReview,
                "run-1:review",
                10_000
            )),
            DispatchOutcome::Dispatched
        );
        assert_eq!(mock.count(), 1);

        // Duplicate within 30s is suppressed.
        assert_eq!(
            dispatcher.dispatch(sample_event(
                NotificationEventKind::ReadyToReview,
                "run-1:review",
                25_000
            )),
            DispatchOutcome::Deduplicated
        );
        assert_eq!(mock.count(), 1);

        // Past cooldown window fires again.
        assert_eq!(
            dispatcher.dispatch(sample_event(
                NotificationEventKind::ReadyToReview,
                "run-1:review",
                45_000
            )),
            DispatchOutcome::Dispatched
        );
        assert_eq!(mock.count(), 2);
    }

    #[test]
    fn webhook_runs_asynchronously_and_logs_failures_without_blocking() {
        let (tx, rx) = mpsc::channel();
        let (log_tx, log_rx) = mpsc::channel();
        let log_tx = Mutex::new(log_tx);
        let cfg = NotificationConfig {
            enabled: true,
            os_native: false,
            events: BTreeSet::from([NotificationEventKind::BudgetCapHit]),
            webhook: Some(WebhookConfig {
                url: "https://hooks.example.test/collide".to_string(),
                secret_header: Some("X-Collide-Secret".to_string()),
                secret_value: Some("top-secret".to_string()),
            }),
            ..Default::default()
        };
        let mock = Arc::new(MockNotifier::new());
        let wh = Arc::new(FailingWebhook {
            tx: Mutex::new(Some(tx)),
        });
        let dispatcher = NotificationDispatcher::new(
            cfg,
            mock.clone(),
            Some(wh),
            Arc::new(move |msg| {
                let _ = log_tx.lock().unwrap().send(msg.to_string());
            }),
        );

        let outcome = dispatcher.dispatch(sample_event(
            NotificationEventKind::BudgetCapHit,
            "run-1:budget",
            1_000,
        ));
        assert_eq!(outcome, DispatchOutcome::Dispatched);
        assert_eq!(mock.count(), 0, "os_native is false");
        let delivered = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(delivered, "https://hooks.example.test/collide:run-1:budget");
        let logged = log_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(logged.contains("simulated 503"), "{logged}");
    }

    #[test]
    fn macos_osascript_escapes_quotes_backslashes_and_strips_newlines() {
        let cmd = macos_osascript_command("Run \"1\"\n", "Path C:\\tmp\r\"done\"");
        assert_eq!(
            cmd,
            r#"display notification "Path C:\\tmp\"done\"" with title "Run \"1\"""#
        );
    }
}
