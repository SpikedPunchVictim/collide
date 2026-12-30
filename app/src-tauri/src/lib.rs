pub mod csp;
#[cfg(feature = "dev-drive")]
pub mod drive;
pub mod endpoint;
pub mod http;
pub mod menu;
pub mod shell;
pub mod terminals;

use collide_core::owner::{RpcError, code};
use collide_core::ui_tools::ToolManifest;
use collide_host::clock::SystemClocks;
use collide_host::daemon::{DaemonPaths, ROOT_ENV};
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
    ChannelEvent, ChannelWindow, DaemonAccess, EventChannel, FileSaver, FolderPicker,
    LaunchStarter, Shell, ShellHandle, SocketAskConnector, SocketLink, UsrBinOpen,
    pump_daemon_events,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::Duration;
use tauri::menu::{Menu, MenuItemBuilder, PredefinedMenuItem, Submenu};
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
use terminals::Terminals;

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

/// The event channel of the webview.
struct WebviewChannel(tauri::AppHandle);

impl EventChannel for WebviewChannel {
    fn is_open(&self) -> bool {
        self.0.get_webview_window(MAIN_WINDOW).is_some()
    }

    fn emit(&self, event: &ChannelEvent) {
        if let Err(error) = self.0.emit_to(MAIN_WINDOW, EVENT_CHANNEL, event) {
            eprintln!(
                "collide: could not send `{}` to the window: {error}",
                event.method
            );
        }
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
            &PredefinedMenuItem::quit(app, None)?,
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
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .menu(build_menu)
        .on_menu_event(|app, event| {
            on_menu_event(event.id().as_ref(), &WebviewReloader(app.clone()));
        })
        .setup(|app| {
            let channel: Arc<dyn EventChannel> = Arc::new(WebviewChannel(app.handle().clone()));
            let (access, distro) = daemon_access()?;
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
        // The page that was going to answer the endpoint's calls is gone when the window closes or reloads.
        .on_window_event(|window, event| {
            if window.label() == MAIN_WINDOW && matches!(event, tauri::WindowEvent::Destroyed) {
                window_gone(window);
            }
        })
        .on_page_load(|webview, payload| {
            let started = payload.event() == tauri::webview::PageLoadEvent::Started;
            if webview.label() == MAIN_WINDOW && started {
                window_gone(webview);
            }
        })
        .invoke_handler(commands())
        .run(tauri::generate_context!())
        .expect("error while running Collide");
}
