pub mod csp;
#[cfg(feature = "dev-drive")]
pub mod drive;
pub mod endpoint;
pub mod http;
pub mod menu;
pub mod shell;
pub mod terminals;
pub mod tray;

use collide_core::owner::queue::{QueueItem, QueueListParams, QueueListResult};
use collide_core::owner::run::{RunListParams, RunListResult, RunScope, RunStopParams, RunSummary};
use collide_core::owner::{RpcError, code};
use collide_core::ui_tools::ToolManifest;
use collide_host::clock::SystemClocks;
use collide_host::daemon::{DaemonPaths, ROOT_ENV};
use collide_host::notifications::{NotificationConfig, NotificationDispatcher, OsNotifier};
use collide_host::secret_store::{SecretStore, secret_store_for_root};
use collide_host::ui_tools::{SecretStoreTokens, UiToolsEndpoint};
use collide_host::wsl;
use endpoint::{DaemonPortStore, EndpointServer, Log, stderr_log};
use menu::{
    Reloader, START_WITH_DEFAULTS, START_WITH_DEFAULTS_KEY, START_WITH_DEFAULTS_LABEL,
    on_menu_event, reload_script,
};
use serde_json::Value;
use shell::{
    CONNECTION_EVENT, ChannelEvent, ChannelWindow, DaemonAccess, EventChannel, FileSaver,
    FolderPicker, LaunchStarter, NotificationSink, Shell, ShellHandle, SocketAskConnector,
    SocketLink, UsrBinOpen, pump_daemon_events,
};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItemBuilder, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use terminals::Terminals;
use tray::{
    APP_QUIT_ID, OPEN_ITEM_EVENT, OPEN_WINDOW_ID, QUIT_ID, QueueNotifier, TRAY_ID, TrayAction,
    TrayMenuModel, TraySnapshot, build_tray_menu, find_run_for_item, load_notification_config,
    notification_config_path, open_window_hash, parse_tray_action, save_notification_config,
    should_prevent_exit, should_use_accessory_policy,
};

pub const NAME: &str = "collide-app";

/// The one command the webview calls (0.2). `app/src/owner/tauri.ts` has the same name; a test keeps the two equal.
pub const RPC_COMMAND: &str = "rpc";

/// The one event channel the webview listens to (0.2). `app/src/owner/tauri.ts` has the same name.
pub const EVENT_CHANNEL: &str = "collide:event";

/// The label of the window, which Tauri gives the first window when the configuration names none.
pub(crate) const MAIN_WINDOW: &str = "main";

/// The port the UI-tools endpoint has until its listener is bound and tells it the real one
/// ([`EndpointServer::start`]).
/// No `Host` names port 0, so no request is accepted before then.
const UNBOUND_PORT: u16 = 0;

/// The tool manifest of the UI-tools endpoint (0.2, 0.11), as `scripts/gen-ui-tools.ts` wrote it from the tools'
/// TypeScript in `app/src/ui/tools.ts`. It is embedded, so a client can list the tools with the window closed.
const UI_TOOLS_MANIFEST: &str = include_str!("../ui-tools-manifest.json");

/// The embedded manifest, read and checked. A file that is not a manifest is a build mistake, so it stops the start.
pub fn ui_tools_manifest() -> ToolManifest {
    let manifest = ToolManifest::from_json(UI_TOOLS_MANIFEST)
        .expect("ui-tools-manifest.json is a tool manifest; run `pnpm gen:ui-tools`");
    manifest
        .check()
        .expect("ui-tools-manifest.json passes the manifest checks; run `pnpm gen:ui-tools`");
    manifest
}

/// The event channel of the webview. Drops emits quietly when the window is closed so the tray keeps running
/// without error spam.
struct WebviewChannel(tauri::AppHandle);

impl EventChannel for WebviewChannel {
    fn is_open(&self) -> bool {
        self.0.get_webview_window(MAIN_WINDOW).is_some()
    }

    fn emit(&self, event: &ChannelEvent) {
        if !self.is_open() {
            return;
        }
        if let Err(error) = self.0.emit_to(MAIN_WINDOW, EVENT_CHANNEL, event) {
            eprintln!(
                "collide: could not send `{}` to the window: {error}",
                event.method
            );
        }
    }
}

/// Event channel wrapper that also nudges the tray refresh loop on Queue or run changes, even when the window is
/// destroyed.
struct TrayAwareChannel {
    inner: Arc<dyn EventChannel>,
    tray_tx: mpsc::SyncSender<()>,
}

impl EventChannel for TrayAwareChannel {
    fn is_open(&self) -> bool {
        self.inner.is_open()
    }

    fn emit(&self, event: &ChannelEvent) {
        let should_refresh = event.method == "queue.changed"
            || (event.method == CONNECTION_EVENT && event.params["state"] == "back")
            || (event.method == "daemon.event"
                && matches!(
                    event.params["body"]["event"].as_str(),
                    Some(
                        "run.transition"
                            | "phase.transition"
                            | "permission.requested"
                            | "permission.answered"
                            | "ask_human.asked"
                            | "ask_human.answered"
                    )
                ));
        if should_refresh {
            let _ = self.tray_tx.try_send(());
        }
        self.inner.emit(event);
    }
}

/// Updates the shared notification dispatcher, persists preferences atomically, and triggers a tray rebuild.
struct TrayNotificationSink {
    dispatcher: Arc<NotificationDispatcher>,
    config_path: PathBuf,
    tray_tx: mpsc::SyncSender<()>,
}

impl NotificationSink for TrayNotificationSink {
    fn set_notifications(&mut self, config: NotificationConfig) -> Result<(), String> {
        let mut next = config;
        // Preserve any externally configured webhook; the window cannot read or overwrite webhook secrets.
        next.webhook = self.dispatcher.config().webhook;
        save_notification_config(&self.config_path, &next)?;
        self.dispatcher.update_config(next);
        let _ = self.tray_tx.try_send(());
        Ok(())
    }
}

/// The webview's `rpc` command: the method and its params. The shell adds the per-client token when it forwards, so no
/// argument here can hold one. A failure rejects the call with the serialized error.
#[tauri::command]
async fn rpc(
    shell: tauri::State<'_, Arc<ShellHandle>>,
    method: String,
    params: Option<Value>,
) -> Result<Value, RpcError> {
    let shell = Arc::clone(&shell);
    tauri::async_runtime::spawn_blocking(move || shell.rpc(method, params))
        .await
        .map_err(|error| {
            RpcError::new(
                code::INTERNAL_ERROR,
                format!("the call did not finish: {error}"),
            )
        })?
}

/// The system's folder picker (ts-0191-nv). It is called only from the shell's thread, never the main one, because a
/// blocking dialog on the main thread would never return. The window cannot reach the plugin: its capability allows the
/// one `rpc` command and the event channel, so the only way to the picker is `shell.pick_folder`.
struct DialogPicker {
    app: tauri::AppHandle,
    /// The WSL distribution the daemon is in, if it is in one: the folder is then one of Linux.
    distro: Option<String>,
}

impl FolderPicker for DialogPicker {
    fn pick(&mut self) -> Result<Option<PathBuf>, String> {
        let mut dialog = self.app.dialog().file();
        if let Some(distro) = &self.distro {
            dialog = dialog.set_directory(format!(r"\\wsl.localhost\{distro}\home"));
        }
        let Some(chosen) = dialog.blocking_pick_folder() else {
            return Ok(None);
        };
        let folder = chosen
            .into_path()
            .map_err(|error| format!("the chosen folder has no path: {error}"))?;
        match &self.distro {
            Some(distro) => wsl::linux_path(distro, &folder.to_string_lossy())
                .map(|path| Some(PathBuf::from(path))),
            None => Ok(Some(folder)),
        }
    }
}

/// The system's save dialog (ts-0446-jf). Called only from the shell's thread, never the main one, so a blocking
/// dialog cannot deadlock the UI. The window cannot reach the dialog plugin directly; its only path is
/// `shell.save_file`.
struct DialogSaver {
    app: tauri::AppHandle,
}

impl FileSaver for DialogSaver {
    fn save(&mut self, filename: &str, content: &str) -> Result<Option<PathBuf>, String> {
        let mut dialog = self.app.dialog().file().set_file_name(filename);
        if let Some(ext) = std::path::Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| !e.is_empty())
        {
            dialog = dialog.add_filter(ext.to_ascii_uppercase(), &[ext]);
        }
        let Some(chosen) = dialog.blocking_save_file() else {
            return Ok(None);
        };
        let path = chosen
            .into_path()
            .map_err(|error| format!("the chosen file has no path: {error}"))?;
        let dir = path
            .parent()
            .ok_or_else(|| "the chosen file has no parent folder".to_string())?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| "the chosen file has no valid name".to_string())?;
        collide_host::atomic_write::write_atomically(
            dir,
            name,
            content.as_bytes(),
            0o644,
            |file| file,
        )
        .map_err(|error| error.to_string())?;
        Ok(Some(path))
    }
}

/// The window's reload (ts-0215-gt): [`reload_script`] run in the main window. The menu's handler asks for it.
pub(crate) struct WebviewReloader(pub(crate) tauri::AppHandle);

impl Reloader for WebviewReloader {
    fn reload(&self, defaults: bool) -> Result<(), String> {
        let window = self
            .0
            .get_webview_window(MAIN_WINDOW)
            .ok_or_else(|| "the window is not open".to_string())?;
        window
            .eval(reload_script(defaults))
            .map_err(|error| error.to_string())
    }
}

/// The app's menu: the standard items a window of text needs (macOS drops them when an app sets a menu of its own), and
/// "Start with Defaults..." in the app's own menu, with its accelerator.
fn build_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let defaults = MenuItemBuilder::with_id(START_WITH_DEFAULTS, START_WITH_DEFAULTS_LABEL)
        .accelerator(START_WITH_DEFAULTS_KEY)
        .build(app)?;
    let quit = MenuItemBuilder::with_id(APP_QUIT_ID, "Quit Collide")
        .accelerator("CmdOrCtrl+Q")
        .build(app)?;
    let application = Submenu::with_items(
        app,
        "Collide",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &defaults,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    Menu::with_items(app, &[&application, &edit, &window])
}

fn build_shell(
    channel: Arc<dyn EventChannel>,
    access: Arc<DaemonAccess>,
    picker: Box<dyn FolderPicker>,
    saver: Box<dyn FileSaver>,
    notifications: Box<dyn NotificationSink>,
    secrets: Arc<dyn SecretStore>,
    log: Log,
) -> Shell {
    let asks_channel = Arc::clone(&channel);
    let endpoint = UiToolsEndpoint::new(
        UNBOUND_PORT,
        ui_tools_manifest(),
        Box::new(SecretStoreTokens::new(secrets, log)),
        Box::new(ChannelWindow::new(channel)),
        Box::new(SystemClocks),
    )
    .expect("the embedded manifest is valid");
    // The one place the real opener is made: a link the person confirmed opens in their browser.
    Shell::new(
        endpoint,
        Box::new(SocketLink::new(Arc::clone(&access))),
        Box::new(UsrBinOpen),
    )
    .with_picker(picker)
    .with_saver(saver)
    .with_notifications(notifications)
    .with_terminals(Terminals::new(
        Arc::clone(&access),
        Arc::clone(&asks_channel),
    ))
    .with_asks(Box::new(SocketAskConnector::new(access)), asks_channel)
}

/// The files of the daemon and the way to start it, from this process's environment (0.2, Starting the daemon), with
/// the WSL distribution the daemon is in, if the person chose one (`collide wsl use`; Windows).
fn daemon_access() -> Result<(Arc<DaemonAccess>, Option<String>), String> {
    let root = std::env::var(ROOT_ENV).ok();
    let home = std::env::var("HOME").ok();
    let paths = DaemonPaths::from_env(root.as_deref(), home.as_deref())?;
    let exe = std::env::current_exe()
        .and_then(collide_host::os::fs::canonicalize)
        .map_err(|error| format!("could not find the app's own executable: {error}"))?;
    let chosen = if cfg!(windows) {
        wsl::read_settings(&paths)
    } else {
        Ok(None)
    };
    let distro = chosen
        .as_ref()
        .ok()
        .and_then(|settings| Some(settings.as_ref()?.distro.clone()));
    let access = Arc::new(
        DaemonAccess::new(
            paths.clone(),
            Box::new(LaunchStarter::new(paths)),
            Arc::new(SystemClocks),
            exe,
        )
        .with_home(home)
        .with_wsl(chosen),
    );
    Ok((access, distro))
}

/// Tells the shell that the main window's page is gone ([`ShellHandle::window_gone`]), and, in a dev-drive build, the
/// drive's calls that wait for it.
fn window_gone<R: tauri::Runtime>(from: &impl Manager<R>) {
    if let Some(shell) = from.try_state::<Arc<ShellHandle>>() {
        shell.window_gone();
    }
    #[cfg(feature = "dev-drive")]
    if let Some(hop) = from.try_state::<Arc<drive::PageHop>>() {
        hop.page_gone("the page reloaded or its window closed");
    }
}

/// How long the event pump waits before it connects again when the stream ends.
const EVENT_RETRY: Duration = Duration::from_secs(1);

/// How often the tray refreshes its cache countdown even without daemon events.
const TRAY_TICK: Duration = Duration::from_secs(30);

/// Timeout for daemon calls made from the tray thread (refresh and stop run).
const TRAY_CALL_WAIT: Duration = Duration::from_secs(5);

/// Holds the tray icon handle and latest snapshot so menu clicks can resolve a Queue item's run id.
struct TrayState {
    latest: Mutex<TraySnapshot>,
    access: Arc<DaemonAccess>,
    refresh_tx: mpsc::SyncSender<()>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Builds a native Tauri tray menu from the pure [`TrayMenuModel`].
fn build_tauri_tray_menu(
    app: &tauri::AppHandle,
    model: &TrayMenuModel,
) -> tauri::Result<Menu<tauri::Wry>> {
    let status = MenuItemBuilder::with_id("tray:status", &model.status_line)
        .enabled(false)
        .build(app)?;
    let cache = MenuItemBuilder::with_id("tray:cache", &model.cache_line)
        .enabled(false)
        .build(app)?;
    let menu = Menu::new(app)?;
    menu.append(&status)?;
    menu.append(&cache)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    for entry in &model.items {
        let item = MenuItemBuilder::with_id(&entry.id, &entry.label).build(app)?;
        menu.append(&item)?;
    }
    if model.hidden_items > 0 {
        let more = MenuItemBuilder::with_id(
            "tray:more-items",
            format!("+ {} more in Queue", model.hidden_items),
        )
        .enabled(false)
        .build(app)?;
        menu.append(&more)?;
    }
    if !model.items.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    let open = MenuItemBuilder::with_id(OPEN_WINDOW_ID, "Open Collide").build(app)?;
    menu.append(&open)?;
    if !model.runs.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
        for entry in &model.runs {
            let item = MenuItemBuilder::with_id(&entry.id, &entry.label).build(app)?;
            menu.append(&item)?;
        }
        if model.hidden_runs > 0 {
            let more = MenuItemBuilder::with_id(
                "tray:more-runs",
                format!("+ {} more live runs", model.hidden_runs),
            )
            .enabled(false)
            .build(app)?;
            menu.append(&more)?;
        }
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    let quit = MenuItemBuilder::with_id(QUIT_ID, "Quit Collide").build(app)?;
    menu.append(&quit)?;
    Ok(menu)
}

/// Switches the macOS activation policy between Regular (Dock icon visible) and Accessory (menu bar only).
#[cfg(target_os = "macos")]
fn set_dock_visible(app: &tauri::AppHandle, visible: bool) {
    let policy = if should_use_accessory_policy(visible) {
        tauri::ActivationPolicy::Accessory
    } else {
        tauri::ActivationPolicy::Regular
    };
    let _ = app.set_activation_policy(policy);
}

#[cfg(not(target_os = "macos"))]
fn set_dock_visible(_app: &tauri::AppHandle, _visible: bool) {}

/// Shows and focuses the main window, rebuilding its destroyed webview when needed.
fn open_main_window(app: &tauri::AppHandle, item_id: Option<&str>, run_id: Option<&str>) {
    set_dock_visible(app, true);
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.set_focus();
        if item_id.is_some() || run_id.is_some() {
            let event = ChannelEvent {
                method: OPEN_ITEM_EVENT.to_string(),
                params: serde_json::json!({ "item": item_id, "run": run_id }),
            };
            let _ = app.emit_to(MAIN_WINDOW, EVENT_CHANNEL, event);
        }
        return;
    }
    let hash = open_window_hash(item_id, run_id);
    let url = format!("index.html{hash}");
    let builder = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::App(url.into()))
        .title("Collide")
        .inner_size(1280.0, 900.0)
        .disable_drag_drop_handler();
    match builder.build() {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(error) => eprintln!("collide: could not open main window: {error}"),
    }
}

/// Handles a parsed tray (or app quit) action.
fn handle_tray_action(app: &tauri::AppHandle, action: TrayAction) {
    match action {
        TrayAction::Quit => app.exit(0),
        TrayAction::OpenWindow => open_main_window(app, None, None),
        TrayAction::OpenItem(item_id) => {
            let run_id = app.try_state::<Arc<TrayState>>().and_then(|state| {
                let snap = state.latest.lock().ok()?;
                let item = snap.queue.iter().find(|i| i.id == item_id)?;
                item.run
                    .clone()
                    .or_else(|| find_run_for_item(item, &snap.live_runs).map(|r| r.id.clone()))
            });
            open_main_window(app, Some(&item_id), run_id.as_deref());
        }
        TrayAction::StopRun(run_id) => {
            let Some(state) = app.try_state::<Arc<TrayState>>() else {
                return;
            };
            let access = Arc::clone(&state.access);
            let refresh_tx = state.refresh_tx.clone();
            let _ = thread::Builder::new()
                .name("collide-tray-stop".into())
                .spawn(move || {
                    match access.connect() {
                        Ok(mut client) => {
                            let params = RunStopParams {
                                run: run_id.clone(),
                                grace_secs: None,
                            };
                            if let Err(error) =
                                client.call::<_, Value>("run.stop", &params, Some(TRAY_CALL_WAIT))
                            {
                                eprintln!("collide: could not stop run {run_id}: {error}");
                            }
                        }
                        Err(error) => {
                            eprintln!("collide: could not connect to stop run {run_id}: {error}");
                        }
                    }
                    let _ = refresh_tx.try_send(());
                });
        }
    }
}

/// Queries the daemon for the current Queue items and live runs without requiring an open webview.
fn fetch_tray_data(access: &DaemonAccess) -> Option<(Vec<QueueItem>, Vec<RunSummary>)> {
    let mut client = access.connect().ok()?;
    let queue_res: QueueListResult = client
        .call(
            "queue.list",
            &QueueListParams {
                board: None,
                run: None,
                kinds: Vec::new(),
            },
            Some(TRAY_CALL_WAIT),
        )
        .ok()?;
    let runs_res: RunListResult = client
        .call(
            "run.list",
            &RunListParams {
                board: None,
                scope: RunScope::Live,
                task: None,
                limit: None,
                cursor: None,
            },
            Some(TRAY_CALL_WAIT),
        )
        .ok()?;
    Some((queue_res.items, runs_res.runs))
}

/// Runs the background loop that refreshes the tray badge, countdown, menu, and opt-in notifications.
fn run_tray_loop(
    app: tauri::AppHandle,
    tray: TrayIcon<tauri::Wry>,
    tray_state: Arc<TrayState>,
    dispatcher: Arc<NotificationDispatcher>,
    rx: mpsc::Receiver<()>,
) {
    let mut notifier = QueueNotifier::new(Arc::clone(&dispatcher));
    let mut refresh = || {
        let Some((queue, live_runs)) = fetch_tray_data(&tray_state.access) else {
            return;
        };
        let cfg = dispatcher.config();
        let _ = notifier.on_snapshot(&queue, &live_runs, now_ms());
        let snapshot = TraySnapshot {
            queue,
            live_runs,
            show_task_titles: cfg.show_task_titles,
        };
        let model = build_tray_menu(&snapshot);
        if let Ok(mut latest) = tray_state.latest.lock() {
            *latest = snapshot;
        }
        let app_for_main = app.clone();
        let tray_for_main = tray.clone();
        let _ = app.run_on_main_thread(move || {
            let title = if model.badge.is_empty() {
                None
            } else {
                Some(model.badge.as_str())
            };
            let _ = tray_for_main.set_title(title);
            let _ = tray_for_main.set_tooltip(Some(model.tooltip.as_str()));
            match build_tauri_tray_menu(&app_for_main, &model) {
                Ok(menu) => {
                    let _ = tray_for_main.set_menu(Some(menu));
                }
                Err(error) => eprintln!("collide: could not update tray menu: {error}"),
            }
        });
    };
    refresh();
    while let Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(TRAY_TICK) {
        // Drain queued nudges so bursts collapse into one refresh.
        while rx.try_recv().is_ok() {}
        refresh();
    }
}

/// The commands the webview may call. A dev-drive build adds the one the page answers the drive with.
#[cfg(feature = "dev-drive")]
fn commands() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![rpc, drive::webview::drive_reply]
}

#[cfg(not(feature = "dev-drive"))]
fn commands() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![rpc]
}

pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .menu(build_menu)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if let Some(action) = parse_tray_action(id) {
                handle_tray_action(app, action);
                return;
            }
            on_menu_event(id, &WebviewReloader(app.clone()));
        })
        .setup(|app| {
            let webview_channel: Arc<dyn EventChannel> =
                Arc::new(WebviewChannel(app.handle().clone()));
            let (tray_tx, tray_rx) = mpsc::sync_channel::<()>(1);
            let channel: Arc<dyn EventChannel> = Arc::new(TrayAwareChannel {
                inner: webview_channel,
                tray_tx: tray_tx.clone(),
            });
            let (access, distro) = daemon_access()?;
            let root = std::env::var(ROOT_ENV).ok();
            let home = std::env::var("HOME").ok();
            let paths = DaemonPaths::from_env(root.as_deref(), home.as_deref())?;
            let config_dir = paths.log_file.parent().unwrap_or(&paths.store_dir);
            let config_path = notification_config_path(config_dir);
            let initial_config = load_notification_config(&config_path);
            let dispatcher = Arc::new(NotificationDispatcher::new(
                initial_config,
                Arc::new(OsNotifier),
                None,
                Arc::new(|msg| eprintln!("collide: {msg}")),
            ));
            let tray_state = Arc::new(TrayState {
                latest: Mutex::new(TraySnapshot::default()),
                access: Arc::clone(&access),
                refresh_tx: tray_tx.clone(),
            });
            app.manage(Arc::clone(&tray_state));

            let initial_model = build_tray_menu(&TraySnapshot::default());
            let initial_menu = build_tauri_tray_menu(app.handle(), &initial_model)?;
            let mut tray_builder = TrayIconBuilder::with_id(TRAY_ID)
                .menu(&initial_menu)
                .tooltip(&initial_model.tooltip)
                .on_menu_event(|app, event| {
                    if let Some(action) = parse_tray_action(event.id().as_ref()) {
                        handle_tray_action(app, action);
                    }
                });
            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            let tray = tray_builder.build(app)?;
            let tray_app = app.handle().clone();
            let tray_loop_state = Arc::clone(&tray_state);
            let tray_dispatcher = Arc::clone(&dispatcher);
            thread::Builder::new()
                .name("collide-tray".into())
                .spawn(move || {
                    run_tray_loop(tray_app, tray, tray_loop_state, tray_dispatcher, tray_rx);
                })?;

            let notification_sink = TrayNotificationSink {
                dispatcher,
                config_path,
                tray_tx,
            };
            let shell_access = Arc::clone(&access);
            let shell_channel = Arc::clone(&channel);
            let picker = DialogPicker {
                app: app.handle().clone(),
                distro,
            };
            let saver = DialogSaver {
                app: app.handle().clone(),
            };
            // The only place the keychain is chosen: a daemon root that is overridden gets a store in memory.
            let secrets = secret_store_for_root(std::env::var(ROOT_ENV).ok().as_deref());
            let shell = Arc::new(ShellHandle::spawn(move || {
                build_shell(
                    shell_channel,
                    shell_access,
                    Box::new(picker),
                    Box::new(saver),
                    Box::new(notification_sink),
                    secrets,
                    stderr_log(),
                )
            }));
            app.manage(Arc::clone(&shell));
            // The listener starts on a thread of its own: it asks the daemon for the port, which may start the daemon.
            let ports = DaemonPortStore::new(Arc::clone(&access));
            thread::Builder::new()
                .name("collide-endpoint-start".into())
                .spawn(
                    move || match EndpointServer::start(&ports, shell, stderr_log()) {
                        Ok(server) => server.wait(),
                        Err(message) => eprintln!("collide: {message}"),
                    },
                )?;
            // The dev drive channel (ts-0225-sz): it starts only with `COLLIDE_DAEMON_ROOT` set, and says why when it
            // does not.
            #[cfg(feature = "dev-drive")]
            {
                let hop = drive::webview::page_hop(app.handle());
                app.manage(Arc::clone(&hop));
                drive::webview::start(app.handle(), hop, std::env::var(ROOT_ENV).ok().as_deref());
            }
            // The pump lives as long as the app does, so its stop flag is never set.
            thread::Builder::new()
                .name("collide-events".into())
                .spawn(move || {
                    let stop = AtomicBool::new(false);
                    pump_daemon_events(&access, channel.as_ref(), &stop, EVENT_RETRY);
                })?;
            Ok(())
        })
        // Closing the window destroys the webview; hide the Dock icon on macOS while only the tray lives.
        .on_window_event(|window, event| {
            if window.label() == MAIN_WINDOW && matches!(event, tauri::WindowEvent::Destroyed) {
                window_gone(window);
                set_dock_visible(window.app_handle(), false);
            }
        })
        .on_page_load(|webview, payload| {
            let started = payload.event() == tauri::webview::PageLoadEvent::Started;
            if webview.label() == MAIN_WINDOW && started {
                window_gone(webview);
            }
        })
        .invoke_handler(commands())
        .build(tauri::generate_context!())
        .expect("error while building Collide");
    app.run(|app, event| match event {
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            if should_prevent_exit(code) {
                api.prevent_exit();
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen {
            has_visible_windows,
            ..
        } if !has_visible_windows => {
            open_main_window(app, None, None);
        }
        _ => {}
    });
}
