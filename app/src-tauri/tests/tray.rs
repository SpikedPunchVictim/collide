//! Tests for the menu bar model, menu and notification text builders (with a seeded title), privacy defaults,
//! opt-in notification dispatch, action parsing, and window lifecycle helpers (ts-0415-he).

use collide_app::tray::{
    APP_QUIT_ID, MAX_MENU_ITEMS, OPEN_ITEM_PREFIX, OPEN_WINDOW_ID, QUIT_ID, QueueNotifier,
    STOP_RUN_PREFIX, TrayAction, TraySnapshot, build_cache_expiring_notification,
    build_queue_notification, build_tray_menu, format_cache_line, format_cache_short,
    format_item_text, format_run_stop_label, format_tray_badge, load_notification_config,
    nearest_cache_window, notification_config_path, open_window_hash, parse_tray_action,
    save_notification_config, should_prevent_exit, should_use_accessory_policy,
};
use collide_core::agent::Money;
use collide_core::owner::queue::{CacheWindow, QueueItem, QueueKind};
use collide_core::owner::run::{RunSummary, RunTaskRef};
use collide_core::state::RunState;
use collide_host::notifications::{
    DispatchOutcome, NotificationConfig, NotificationDispatcher, NotificationEvent,
    NotificationEventKind, Notifier,
};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

const SEEDED_TASK_TITLE: &str = "SECRET_SEEDED_TASK_TITLE_DO_NOT_LEAK";
const SEEDED_ITEM_TITLE: &str = "SECRET_SEEDED_QUEUE_TITLE_DO_NOT_LEAK";

struct RecordingNotifier {
    events: Mutex<Vec<NotificationEvent>>,
}

impl RecordingNotifier {
    fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
        }
    }

    fn taken(&self) -> Vec<NotificationEvent> {
        self.events.lock().unwrap().clone()
    }
}

impl Notifier for RecordingNotifier {
    fn platform_name(&self) -> &'static str {
        "recording"
    }

    fn notify(&self, event: &NotificationEvent) -> Result<(), String> {
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}

fn seeded_run(id: &str) -> RunSummary {
    RunSummary {
        id: id.to_string(),
        board: Some("demo-board".to_string()),
        tasks: vec![RunTaskRef {
            key: "ts-9999-xx".to_string(),
            status: "in_progress".to_string(),
            title: Some(SEEDED_TASK_TITLE.to_string()),
        }],
        line: "main".to_string(),
        workflow: "collide/build".to_string(),
        state: RunState::Running {},
        started_ms: 1_000,
        ended_ms: None,
        workspace: None,
        task_file: None,
        from_desk: false,
        budget_usd: None,
        progress: None,
        last_output_ms: None,
        phases: Vec::new(),
        warnings: Vec::new(),
        config_edits: Vec::new(),
    }
}

fn seeded_item(id: &str, kind: QueueKind, run: Option<&str>, warm_secs: Option<u64>) -> QueueItem {
    QueueItem {
        id: id.to_string(),
        kind,
        run: run.map(ToOwned::to_owned),
        phase: Some("build".to_string()),
        task: Some("ts-9999-xx".to_string()),
        since_ms: 2_000,
        title: SEEDED_ITEM_TITLE.to_string(),
        permission: None,
        host: None,
        source: None,
        detail: Some("SECRET_DETAIL_TEXT".to_string()),
        status: None,
        untrusted_input: true,
        cache: warm_secs.map(|warm_secs_left| CacheWindow {
            warm_secs_left,
            resume_cost: Some(Money {
                amount: 1.25,
                currency: "USD".to_string(),
            }),
        }),
        reset_ms: None,
        show: Vec::new(),
        tokens: Vec::new(),
        answers: Vec::new(),
    }
}

#[test]
fn menu_and_text_builders_omit_seeded_titles_when_setting_is_off() {
    let run = seeded_run("run-42");
    let item = seeded_item("q-1", QueueKind::Permission, Some("run-42"), Some(480));
    let snapshot = TraySnapshot {
        queue: vec![item.clone()],
        live_runs: vec![run.clone()],
        show_task_titles: false,
    };

    let model = build_tray_menu(&snapshot);
    assert_eq!(model.badge, "1 · 8m");
    assert_eq!(model.status_line, "Queue: 1 waiting");
    assert_eq!(model.cache_line, "Cache: expiring · 8m left");
    assert!(model.tooltip.contains("1 waiting"), "{}", model.tooltip);
    assert!(model.tooltip.contains("8m left"), "{}", model.tooltip);

    assert_eq!(model.items.len(), 1);
    assert_eq!(model.items[0].id, format!("{OPEN_ITEM_PREFIX}q-1"));
    assert!(
        model.items[0].label.contains("Permission request"),
        "{}",
        model.items[0].label
    );
    assert!(
        model.items[0].label.contains("demo-board"),
        "{}",
        model.items[0].label
    );
    assert!(
        model.items[0].label.contains("collide/build"),
        "{}",
        model.items[0].label
    );
    assert!(
        model.items[0].label.contains("run-42"),
        "{}",
        model.items[0].label
    );
    assert!(
        !model.items[0].label.contains(SEEDED_TASK_TITLE),
        "leaked task title: {}",
        model.items[0].label
    );
    assert!(
        !model.items[0].label.contains(SEEDED_ITEM_TITLE),
        "leaked item title: {}",
        model.items[0].label
    );
    assert!(
        !model.items[0].label.contains("SECRET_DETAIL_TEXT"),
        "leaked detail: {}",
        model.items[0].label
    );

    assert_eq!(model.runs.len(), 1);
    assert_eq!(model.runs[0].id, format!("{STOP_RUN_PREFIX}run-42"));
    assert!(model.runs[0].label.starts_with("Stop "));
    assert!(!model.runs[0].label.contains(SEEDED_TASK_TITLE));

    // Verify notification builders also withhold every seeded title when off.
    let notif = build_queue_notification(&item, Some(&run), false, 10_000);
    assert_eq!(notif.kind, NotificationEventKind::NeedsHumanInput);
    assert_eq!(notif.title, "Collide");
    assert!(!notif.body.contains(SEEDED_TASK_TITLE), "{}", notif.body);
    assert!(!notif.body.contains(SEEDED_ITEM_TITLE), "{}", notif.body);
    assert!(!notif.body.contains("SECRET_DETAIL_TEXT"), "{}", notif.body);
    assert!(notif.body.contains("Permission request"), "{}", notif.body);
    assert!(notif.body.contains("run-42"), "{}", notif.body);

    let cache_notif = build_cache_expiring_notification(&item, Some(&run), false, 10_000)
        .expect("480s < 600s emits expiring cache notification");
    assert_eq!(cache_notif.kind, NotificationEventKind::CacheExpiring);
    assert!(!cache_notif.body.contains(SEEDED_TASK_TITLE));
    assert!(!cache_notif.body.contains(SEEDED_ITEM_TITLE));
    assert!(cache_notif.body.contains("8m left"));
}

#[test]
fn menu_and_text_builders_include_sanitized_seeded_title_when_opted_in() {
    let mut run = seeded_run("run-42");
    run.tasks[0].title = Some(format!("  {SEEDED_TASK_TITLE}\n\tline2  "));
    let item = seeded_item("q-1", QueueKind::Review, Some("run-42"), Some(900));

    let text = format_item_text(&item, Some(&run), true);
    assert!(text.contains(SEEDED_TASK_TITLE), "{text}");
    assert!(text.contains("line2"), "{text}");
    assert!(!text.contains('\n'), "{text}");
    assert!(!text.contains('\t'), "{text}");

    let stop_label = format_run_stop_label(&run, true);
    assert!(stop_label.contains(SEEDED_TASK_TITLE), "{stop_label}");

    let notif = build_queue_notification(&item, Some(&run), true, 20_000);
    assert_eq!(notif.kind, NotificationEventKind::ReadyToReview);
    assert!(notif.body.contains(SEEDED_TASK_TITLE), "{}", notif.body);

    // Without a run task title, opted-in formatting falls back to item.title.
    let item_only = seeded_item("q-2", QueueKind::AskHuman, None, None);
    let fallback_text = format_item_text(&item_only, None, true);
    assert!(fallback_text.contains(SEEDED_ITEM_TITLE), "{fallback_text}");
    let hidden_text = format_item_text(&item_only, None, false);
    assert!(!hidden_text.contains(SEEDED_ITEM_TITLE), "{hidden_text}");
}

#[test]
fn nearest_cache_countdown_and_badge_reflect_closest_expiry() {
    let empty: Vec<QueueItem> = Vec::new();
    assert!(nearest_cache_window(&empty).is_none());
    assert_eq!(format_tray_badge(0, None), "");
    assert_eq!(format_cache_short(None), None);
    assert_eq!(format_cache_line(None), "Cache: none");

    let items = vec![
        seeded_item("q-warm", QueueKind::Review, Some("r1"), Some(1_200)),
        seeded_item("q-soon", QueueKind::Permission, Some("r2"), Some(180)),
        seeded_item("q-none", QueueKind::SourceCheck, None, None),
    ];
    let nearest = nearest_cache_window(&items);
    assert_eq!(nearest.map(|c| c.warm_secs_left), Some(180));
    assert_eq!(format_cache_short(nearest), Some("3m".to_string()));
    assert_eq!(format_cache_line(nearest), "Cache: expiring · 3m left");
    assert_eq!(format_tray_badge(items.len(), nearest), "3 · 3m");

    let cold = CacheWindow {
        warm_secs_left: 0,
        resume_cost: None,
    };
    assert_eq!(format_cache_short(Some(&cold)), Some("cold".to_string()));
    assert_eq!(format_cache_line(Some(&cold)), "Cache: cold");
    assert_eq!(format_tray_badge(2, Some(&cold)), "2 · cold");

    let under_min = CacheWindow {
        warm_secs_left: 42,
        resume_cost: None,
    };
    assert_eq!(
        format_cache_short(Some(&under_min)),
        Some("<1m".to_string())
    );
    assert_eq!(format_cache_line(Some(&under_min)), "Cache: expiring · 1m left");
}

#[test]
fn nearest_cache_window_prefers_active_warm_countdown_over_cold() {
    let cold_first = vec![
        seeded_item("q-cold", QueueKind::Review, Some("r1"), Some(0)),
        seeded_item("q-warm-far", QueueKind::Review, Some("r2"), Some(900)),
        seeded_item("q-warm-soon", QueueKind::Permission, Some("r3"), Some(300)),
    ];
    let nearest = nearest_cache_window(&cold_first);
    assert_eq!(nearest.map(|c| c.warm_secs_left), Some(300));
    assert_eq!(format_tray_badge(cold_first.len(), nearest), "3 · 5m");
    assert_eq!(format_cache_line(nearest), "Cache: expiring · 5m left");

    let warm_then_cold = vec![
        seeded_item("q-warm", QueueKind::Review, Some("r1"), Some(300)),
        seeded_item("q-cold", QueueKind::Review, Some("r2"), Some(0)),
    ];
    assert_eq!(
        nearest_cache_window(&warm_then_cold).map(|c| c.warm_secs_left),
        Some(300)
    );

    let all_cold = vec![
        seeded_item("q-cold-1", QueueKind::Review, Some("r1"), Some(0)),
        seeded_item("q-cold-2", QueueKind::Review, Some("r2"), Some(0)),
    ];
    assert_eq!(
        nearest_cache_window(&all_cold).map(|c| c.warm_secs_left),
        Some(0)
    );
    assert_eq!(format_tray_badge(2, nearest_cache_window(&all_cold)), "2 · cold");
}

#[test]
fn queue_notifier_dedups_cache_expiring_across_ticks_and_seeds_launch_expiring() {
    let run = seeded_run("run-42");
    let recorder = Arc::new(RecordingNotifier::new());
    let dispatcher = Arc::new(NotificationDispatcher::new(
        NotificationConfig {
            enabled: true,
            os_native: true,
            show_task_titles: false,
            events: NotificationEventKind::ALL.into_iter().collect(),
            webhook: None,
        },
        recorder.clone(),
        None,
        Arc::new(|_| {}),
    ));
    let mut notifier = QueueNotifier::new(Arc::clone(&dispatcher));

    // Item already expiring at launch is seeded and must not fire on the first 30s tick.
    let at_launch = seeded_item("q-launch", QueueKind::Review, Some("run-42"), Some(400));
    assert!(
        notifier
            .on_snapshot(std::slice::from_ref(&at_launch), std::slice::from_ref(&run), 0)
            .is_empty()
    );
    let after_launch_tick =
        notifier.on_snapshot(std::slice::from_ref(&at_launch), std::slice::from_ref(&run), 30_000);
    assert!(after_launch_tick.is_empty(), "{after_launch_tick:?}");
    assert!(recorder.taken().is_empty());

    // Item transitioning from warm (>= 600s) into expiring (< 600s) fires once even past the 60s dedup window.
    let warm = seeded_item("q-item", QueueKind::Review, Some("run-42"), Some(900));
    let _ = notifier.on_snapshot(&[at_launch.clone(), warm], std::slice::from_ref(&run), 60_000);
    assert_eq!(recorder.taken().len(), 1, "new queue item fires once");

    let expiring = seeded_item("q-item", QueueKind::Review, Some("run-42"), Some(550));
    let t1 = notifier.on_snapshot(
        &[at_launch.clone(), expiring.clone()],
        std::slice::from_ref(&run),
        90_000,
    );
    assert_eq!(t1, vec![DispatchOutcome::Dispatched]);
    assert_eq!(recorder.taken().len(), 2);
    assert_eq!(recorder.taken()[1].kind, NotificationEventKind::CacheExpiring);

    // Subsequent 30s ticks well past the 60s dispatcher dedup window must not re-dispatch.
    for ts in [120_000, 160_000, 220_000, 300_000] {
        let again = notifier.on_snapshot(
            &[at_launch.clone(), expiring.clone()],
            std::slice::from_ref(&run),
            ts,
        );
        assert!(again.is_empty(), "tick {ts} re-dispatched: {again:?}");
    }
    assert_eq!(recorder.taken().len(), 2);

    // Leaving the queue prunes the ID so a fresh expiring episode notifies again.
    assert!(
        notifier
            .on_snapshot(std::slice::from_ref(&at_launch), std::slice::from_ref(&run), 330_000)
            .is_empty()
    );
    let reentered = notifier.on_snapshot(
        &[at_launch, expiring],
        std::slice::from_ref(&run),
        360_000,
    );
    assert_eq!(reentered.len(), 2, "new queue item + cache expiring: {reentered:?}");
    assert_eq!(recorder.taken().len(), 4);
}

#[test]
fn queue_notifier_skips_marking_expiring_while_disabled_and_fires_once_enabled() {
    let run = seeded_run("run-42");
    let recorder = Arc::new(RecordingNotifier::new());
    let dispatcher = Arc::new(NotificationDispatcher::new(
        NotificationConfig::default(),
        recorder.clone(),
        None,
        Arc::new(|_| {}),
    ));
    let mut notifier = QueueNotifier::new(Arc::clone(&dispatcher));

    let warm = seeded_item("q-item", QueueKind::Review, Some("run-42"), Some(900));
    assert!(notifier.on_snapshot(&[warm], std::slice::from_ref(&run), 0).is_empty());

    let expiring = seeded_item("q-item", QueueKind::Review, Some("run-42"), Some(500));
    let off = notifier.on_snapshot(std::slice::from_ref(&expiring), std::slice::from_ref(&run), 30_000);
    assert_eq!(off, vec![DispatchOutcome::Disabled]);
    assert!(recorder.taken().is_empty());

    dispatcher.update_config(NotificationConfig {
        enabled: true,
        os_native: true,
        show_task_titles: false,
        events: NotificationEventKind::ALL.into_iter().collect(),
        webhook: None,
    });
    let on = notifier.on_snapshot(std::slice::from_ref(&expiring), std::slice::from_ref(&run), 60_000);
    assert_eq!(on, vec![DispatchOutcome::Dispatched]);
    assert_eq!(recorder.taken().len(), 1);
    assert_eq!(recorder.taken()[0].kind, NotificationEventKind::CacheExpiring);

    let later = notifier.on_snapshot(&[expiring], std::slice::from_ref(&run), 150_000);
    assert!(later.is_empty(), "{later:?}");
}

#[test]
fn queue_notifier_is_silent_by_default_and_never_floods_initial_snapshot() {
    let run = seeded_run("run-42");
    let first = seeded_item("q-old", QueueKind::Review, Some("run-42"), Some(1_200));
    let second = seeded_item("q-new", QueueKind::Permission, Some("run-42"), Some(1_200));

    let recorder = Arc::new(RecordingNotifier::new());
    let dispatcher = Arc::new(NotificationDispatcher::new(
        NotificationConfig::default(),
        recorder.clone(),
        None,
        Arc::new(|_| {}),
    ));
    let mut notifier = QueueNotifier::new(Arc::clone(&dispatcher));

    // Default config is strictly off.
    assert!(!notifier.config().enabled);
    assert!(!notifier.config().show_task_titles);

    // First snapshot seeds known items without firing anything.
    assert!(notifier.on_snapshot(std::slice::from_ref(&first), std::slice::from_ref(&run), 1_000).is_empty());

    // Even when a new item arrives, default off emits nothing.
    let off_outcomes = notifier.on_snapshot(&[first.clone(), second.clone()], std::slice::from_ref(&run), 2_000);
    assert_eq!(off_outcomes, vec![DispatchOutcome::Disabled]);
    assert!(recorder.taken().is_empty());

    // Once the user enables notifications (with show_task_titles still false), a new item notifies with no task text.
    dispatcher.update_config(NotificationConfig {
        enabled: true,
        os_native: true,
        show_task_titles: false,
        events: NotificationEventKind::ALL.into_iter().collect(),
        webhook: None,
    });
    let third = seeded_item("q-third", QueueKind::Permission, Some("run-42"), Some(1_200));
    let on_outcomes = notifier.on_snapshot(
        &[first, second, third],
        std::slice::from_ref(&run),
        3_000,
    );
    assert_eq!(on_outcomes, vec![DispatchOutcome::Dispatched]);
    let sent = recorder.taken();
    assert_eq!(sent.len(), 1);
    assert!(!sent[0].body.contains(SEEDED_TASK_TITLE), "{}", sent[0].body);
    assert!(!sent[0].body.contains(SEEDED_ITEM_TITLE), "{}", sent[0].body);
    assert!(sent[0].body.contains("Permission request"), "{}", sent[0].body);
    assert!(sent[0].body.contains("run-42"), "{}", sent[0].body);
}

#[test]
fn menu_caps_items_and_never_offers_approve_or_deny_actions() {
    let items: Vec<QueueItem> = (0..(MAX_MENU_ITEMS + 3))
        .map(|i| seeded_item(&format!("q-{i}"), QueueKind::Permission, Some("r1"), None))
        .collect();
    let model = build_tray_menu(&TraySnapshot {
        queue: items,
        live_runs: Vec::new(),
        show_task_titles: false,
    });
    assert_eq!(model.items.len(), MAX_MENU_ITEMS);
    assert_eq!(model.hidden_items, 3);
    for entry in &model.items {
        assert!(entry.id.starts_with(OPEN_ITEM_PREFIX));
        assert!(!entry.label.to_lowercase().contains("approve"));
        assert!(!entry.label.to_lowercase().contains("deny"));
    }

    assert_eq!(parse_tray_action(OPEN_WINDOW_ID), Some(TrayAction::OpenWindow));
    assert_eq!(
        parse_tray_action("tray:open-item:q-7"),
        Some(TrayAction::OpenItem("q-7".to_string()))
    );
    assert_eq!(
        parse_tray_action("tray:stop-run:run-42"),
        Some(TrayAction::StopRun("run-42".to_string()))
    );
    assert_eq!(parse_tray_action(QUIT_ID), Some(TrayAction::Quit));
    assert_eq!(parse_tray_action(APP_QUIT_ID), Some(TrayAction::Quit));
    assert_eq!(parse_tray_action("tray:open-item:"), None);
    assert_eq!(parse_tray_action("tray:stop-run:"), None);
    assert_eq!(parse_tray_action("approve:q-1"), None);
}

#[test]
fn window_lifecycle_and_reopen_hash_rules() {
    assert!(should_prevent_exit(None));
    assert!(!should_prevent_exit(Some(0)));
    assert!(should_use_accessory_policy(false));
    assert!(!should_use_accessory_policy(true));

    assert_eq!(open_window_hash(None, None), "");
    assert_eq!(
        open_window_hash(Some("q/1&a"), Some("run-42")),
        "#open_item=q%2F1%26a&open_run=run-42"
    );
}

#[test]
fn notification_config_defaults_off_and_round_trips_atomically() {
    let dir = std::env::temp_dir().join(format!("collide-tray-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = notification_config_path(&dir);

    let missing = load_notification_config(&path);
    assert!(!missing.enabled);
    assert!(!missing.show_task_titles);

    let custom = NotificationConfig {
        enabled: true,
        os_native: true,
        show_task_titles: true,
        events: BTreeSet::from([NotificationEventKind::ReadyToReview]),
        webhook: None,
    };
    save_notification_config(&path, &custom).unwrap();
    assert_eq!(load_notification_config(&path), custom);

    // Corrupt file falls back safely to disabled defaults.
    std::fs::write(&path, b"{not json").unwrap();
    let fallback = load_notification_config(&path);
    assert!(!fallback.enabled);
    assert!(!fallback.show_task_titles);

    let _ = std::fs::remove_dir_all(&dir);
}
