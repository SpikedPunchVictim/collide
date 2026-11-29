//! The Tauri side of the dev drive channel (ts-0225-sz): the [`Window`] over the app's main window, the event that
//! carries a call to the page, the command the page answers with, and the start. [`crate::run`] wires it, in a build
//! with the feature `dev-drive` only. A test does not reach this file: it needs a window, and the drive's tests run
//! over a fake page hop and a fake window (`app/src-tauri/tests/drive.rs`).

use super::{Drive, DriveServer, EVENT, PageFailure, PageHop, PageReply, Window, snapshot};
use crate::endpoint::stderr_log;
use crate::menu::on_menu_event;
use crate::{MAIN_WINDOW, WebviewReloader};
use serde_json::Value;
use std::sync::Arc;
use std::thread;
use tauri::{Emitter, Manager};

/// The window of the app: its image, its menu, its reload and its end.
struct TauriWindow(tauri::AppHandle);

impl Window for TauriWindow {
    fn screenshot(&self) -> Result<Vec<u8>, String> {
        snapshot::png_of_window(&self.0, MAIN_WINDOW)
    }

    /// Runs the item through the handler the menu's own events use, so an item does in a drive what it does from the
    /// menu.
    fn menu(&self, id: &str) -> Result<bool, String> {
        Ok(on_menu_event(id, &WebviewReloader(self.0.clone())))
    }

    fn reload(&self) -> Result<(), String> {
        let window = self
            .0
            .get_webview_window(MAIN_WINDOW)
            .ok_or_else(|| "the window is not open".to_string())?;
        window.reload().map_err(|error| error.to_string())
    }

    fn quit(&self) -> Result<(), String> {
        self.0.exit(0);
        Ok(())
    }
}

/// The hop that sends each call to the main window as the event [`EVENT`].
pub fn page_hop(app: &tauri::AppHandle) -> Arc<PageHop> {
    let app = app.clone();
    Arc::new(PageHop::new(Box::new(move |call| {
        app.emit_to(MAIN_WINDOW, EVENT, call)
            .map_err(|error| error.to_string())
    })))
}

/// The page's answer to a call: the call's id and its result or its failure. The page's first answer, with id 0, says
/// its driver listens. An answer to a call that is no longer waiting is dropped.
#[tauri::command]
pub fn drive_reply(
    hop: tauri::State<'_, Arc<PageHop>>,
    id: u64,
    result: Option<Value>,
    error: Option<PageFailure>,
) {
    hop.reply(PageReply { id, result, error });
}

/// Starts the listener, when `COLLIDE_DAEMON_ROOT` (`root`) allows it, on a thread that lives as long as the app. When
/// it does not start, one line says why.
pub fn start(app: &tauri::AppHandle, hop: Arc<PageHop>, root: Option<&str>) {
    let dir = match super::root_gate(root) {
        Ok(dir) => dir,
        Err(why) => {
            eprintln!("{why}");
            return;
        }
    };
    let window: Arc<dyn Window> = Arc::new(TauriWindow(app.clone()));
    let drive = Arc::new(Drive::new(hop, window, &dir));
    match DriveServer::start(root, drive, stderr_log()) {
        Ok(server) => {
            let spawned = thread::Builder::new()
                .name("collide-drive-wait".into())
                .spawn(move || server.wait());
            if let Err(error) = spawned {
                eprintln!("collide: dev-drive could not keep its listener: {error}");
            }
        }
        Err(why) => eprintln!("{why}"),
    }
}
