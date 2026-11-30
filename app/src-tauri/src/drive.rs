//! The dev drive channel (ts-0225-sz; plan, Stage 6b, Dev tools): a loopback listener that lets an agent operate the
//! dev app's window from outside. It is in a build only when the cargo feature `dev-drive` is on, and `collide-checks`
//! fails when a bundle, a release script or a default feature turns that on.
//!
//! ```text
//! pnpm drive ── POST /rpc (JSON-RPC 2.0, bearer token) ──▶ DriveServer ──▶ Drive::handle
//!                                                                │ snapshot, click, type, key, wait_for, console
//!                          the page's driver ◀── event `collide:drive` ── PageHop ◀┘
//!                          the page's driver ── command `drive_reply` ──▶ PageHop::reply
//!                                                                │ screenshot, menu, reload, quit
//!                                                                └──▶ Window (the Tauri window, in `webview`)
//! ```
//!
//! ## The door
//!
//! The drive does what a person's hands do, the Queue's confirmations included, so it is a dev-only door:
//!
//! - it listens only when `COLLIDE_DAEMON_ROOT` is set and not empty ([`root_gate`]), so never over the person's own
//!   daemon. Without it the app logs one line and starts nothing, and no file is written;
//! - it binds 127.0.0.1 on a port the system picks, and writes `{port, token}` to `<root>/run/drive.json`, mode 0600,
//!   in the run folder after the same check as the socket's folder ([`write_drive_file`]);
//! - a request needs the `Host`, the `Origin` and the token that the UI-tools endpoint's listener needs, and its body
//!   is capped (`guard`);
//! - the methods are fixed. No method runs a script that the caller sends, and there is no `eval`: every param is
//!   checked against its method's table before anything is sent to the page (`check_params`).
//!
//! The methods stay out of the agent's UI tools (`app/src/ui/tools.ts`, the manifest) and out of the UI-tools
//! endpoint: the driver is a person's hands, and an agent's tools are not.
//!
//! ## The page's side
//!
//! [`PageHop`] sends a call to the page as the event [`EVENT`], with an id, and waits for the page to answer through
//! the shell's own command `drive_reply` with that id. A call the page does not answer in time is a JSON-RPC error
//! ([`code::PAGE_TIMEOUT`]); a page that goes (a reload, a closed window) answers every waiting call at once
//! ([`code::PAGE_GONE`]). The page says when its driver listens (an answer with id [`READY_ID`]), and no call is sent
//! before then.

pub mod snapshot;
pub mod webview;

use crate::endpoint::{self, Log};
use crate::http::{self, ReadError, Request};
use collide_core::owner::{
    Request as RpcRequest, RequestId, Response, RpcError, code as rpc_code, tokens_match,
};
use collide_host::atomic_write::write_atomically;
use collide_host::auth::{StdFs, check_socket_dir, daemon_uid};
use collide_host::daemon::DaemonPaths;
use collide_host::ui_tools::HttpResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The drive file's name, in the daemon root's `run` folder.
pub const FILE_NAME: &str = "drive.json";

/// The one path the listener answers.
pub const RPC_PATH: &str = "/rpc";

/// The largest body the listener takes, in bytes: 1 MB, as the UI-tools endpoint's.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

/// The event a call goes to the page on. `app/src/dev/drive/tauri.ts` has the same name; a test keeps the two equal.
pub const EVENT: &str = "collide:drive";

/// The command the page answers with. `app/src/dev/drive/tauri.ts` has the same name; a test keeps the two equal.
pub const REPLY_COMMAND: &str = "drive_reply";

/// The id of the page's "my driver listens" answer. A call's id is never this one.
pub const READY_ID: u64 = 0;

/// The folder below the root where screenshots go.
const SHOTS_DIR: &str = "drive";

/// How long a connection may take to send its request, and to take its answer.
const IO_WAIT: Duration = Duration::from_secs(10);

/// How long the drive waits for the page to answer a call, and for the page's driver to listen.
const PAGE_WAIT: Duration = Duration::from_secs(10);

/// The `wait_for` deadline when the caller gives none, and the longest it may be, in milliseconds.
const DEFAULT_WAIT_MS: u64 = 5_000;
const MAX_WAIT_MS: u64 = 120_000;

/// The fixed methods.
pub mod method {
    pub const SNAPSHOT: &str = "drive.snapshot";
    pub const CLICK: &str = "drive.click";
    pub const TYPE: &str = "drive.type";
    pub const KEY: &str = "drive.key";
    pub const WAIT_FOR: &str = "drive.wait_for";
    pub const MENU: &str = "drive.menu";
    pub const SCREENSHOT: &str = "drive.screenshot";
    pub const CONSOLE: &str = "drive.console";
    pub const RELOAD: &str = "drive.reload";
    pub const QUIT: &str = "drive.quit";
}

/// The drive's own error codes, in the server range and clear of the owner's (`collide_core::owner::code`).
pub mod code {
    /// The page did not answer in time.
    pub const PAGE_TIMEOUT: i64 = -32020;
    /// The page answered with a failure: no node matched, more than one did, a wait ran out. `data.kind` says which.
    pub const PAGE_FAILED: i64 = -32021;
    /// The page is not there or its driver does not listen: a closed window, a page that reloaded, a build with no
    /// driver.
    pub const PAGE_GONE: i64 = -32022;
    /// The window could not do it: no image, a menu that failed.
    pub const WINDOW_FAILED: i64 = -32023;
}

// ---- the gate and the file --------------------------------------------------------------------------------------

/// The daemon root the drive may use, from the value of `COLLIDE_DAEMON_ROOT`. A root that is unset or empty is the
/// person's own daemon, and the drive never listens over it. The error is the one line the app logs.
pub fn root_gate(root: Option<&str>) -> Result<PathBuf, String> {
    match root {
        Some(root) if !root.is_empty() => Ok(PathBuf::from(root)),
        _ => Err("collide: dev-drive is built in, but COLLIDE_DAEMON_ROOT is not set, so the drive listener does not \
                  start (it never runs over your own daemon)"
            .to_string()),
    }
}

/// What `<root>/run/drive.json` holds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DriveFile {
    pub port: u16,
    pub token: String,
}

/// Writes the drive file in the run folder of `paths`, mode 0600, after the folder's own check: it is made 0700 when
/// it is missing, and refused when it is not the user's own or not 0700 (as for the socket and the app's file,
/// `collide_host::auth::write_app_executable`). The file is written beside itself and renamed over.
pub fn write_drive_file(paths: &DaemonPaths, file: &DriveFile) -> Result<(), String> {
    check_socket_dir(&StdFs, daemon_uid(), &paths.socket_dir).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec(file).expect("a port and a token are JSON");
    write_atomically(&paths.socket_dir, FILE_NAME, &bytes, 0o600, |file| file)
        .map_err(|error| format!("could not write {FILE_NAME}: {error}"))
}

/// 32 random bytes as hex, from the system.
fn make_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    File::open("/dev/urandom")
        .and_then(|mut random| random.read_exact(&mut bytes))
        .map_err(|error| format!("could not read a random token: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

// ---- the page hop -----------------------------------------------------------------------------------------------

/// A call as the page is sent it.
#[derive(Debug, Clone, Serialize)]
pub struct PageCall {
    pub id: u64,
    /// The method without the `drive.` prefix: `snapshot`, `click`, `type`, `key`, `wait_for`, `console`.
    pub method: String,
    pub params: Value,
}

/// A failure the page reports.
#[derive(Debug, Clone, Deserialize)]
pub struct PageFailure {
    /// `no_match`, `ambiguous`, `timeout` or `failed`.
    pub kind: String,
    pub message: String,
}

/// The page's answer, as `drive_reply` carries it.
#[derive(Debug, Clone, Deserialize)]
pub struct PageReply {
    pub id: u64,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<PageFailure>,
}

/// Why a call did not come back with a result.
#[derive(Debug, Clone)]
pub enum PageError {
    /// The page did not answer within this long.
    Timeout(Duration),
    /// The page is gone, or its driver does not listen.
    Gone(String),
    /// The page answered with a failure.
    Failed(PageFailure),
}

/// How a call reaches the page: the app emits an event, a test records it.
pub type Emit = Box<dyn Fn(&PageCall) -> Result<(), String> + Send + Sync>;

type Waiting = mpsc::Sender<Result<Value, PageError>>;

#[derive(Default)]
struct HopState {
    ready: bool,
    waiting: HashMap<u64, Waiting>,
}

/// The calls the page has been sent and not yet answered, and whether its driver listens.
pub struct PageHop {
    emit: Emit,
    next: AtomicU64,
    state: Mutex<HopState>,
    changed: Condvar,
}

impl PageHop {
    pub fn new(emit: Emit) -> PageHop {
        PageHop {
            emit,
            next: AtomicU64::new(READY_ID + 1),
            state: Mutex::new(HopState::default()),
            changed: Condvar::new(),
        }
    }

    fn locked(&self) -> std::sync::MutexGuard<'_, HopState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Says whether the page's driver listens. A call waits for it.
    pub fn set_ready(&self, ready: bool) {
        self.locked().ready = ready;
        self.changed.notify_all();
    }

    /// The page is gone (it reloads, or its window closed): its driver does not listen, and every call that waits for
    /// it is answered with `why` at once.
    pub fn page_gone(&self, why: &str) {
        let mut state = self.locked();
        state.ready = false;
        for (_, waiting) in state.waiting.drain() {
            let _ = waiting.send(Err(PageError::Gone(why.to_string())));
        }
        drop(state);
        self.changed.notify_all();
    }

    /// Sends `method` to the page and waits for its answer, for `within` in all, the wait for a driver that is not yet
    /// listening included.
    pub fn call(&self, method: &str, params: Value, within: Duration) -> Result<Value, PageError> {
        let deadline = Instant::now() + within;
        let mut state = self.locked();
        while !state.ready {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(PageError::Gone(
                    "the page's driver is not listening: the window is closed or still loading, or the page was built \
                     without the driver"
                        .to_string(),
                ));
            }
            state = self
                .changed
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (send, receive) = mpsc::channel();
        state.waiting.insert(id, send);
        drop(state);
        let call = PageCall {
            id,
            method: method.to_string(),
            params,
        };
        if let Err(why) = (self.emit)(&call) {
            self.locked().waiting.remove(&id);
            return Err(PageError::Gone(format!(
                "the call could not be sent to the page: {why}"
            )));
        }
        match receive.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => {
                self.locked().waiting.remove(&id);
                Err(PageError::Timeout(within))
            }
            Err(RecvTimeoutError::Disconnected) => {
                Err(PageError::Gone("the page's answer was lost".to_string()))
            }
        }
    }

    /// The page's answer. [`READY_ID`] says its driver listens. It gives whether a call was waiting for it: an answer
    /// to a call that timed out, or to none, is dropped.
    pub fn reply(&self, reply: PageReply) -> bool {
        if reply.id == READY_ID {
            self.set_ready(true);
            return true;
        }
        let waiting = self.locked().waiting.remove(&reply.id);
        let Some(waiting) = waiting else { return false };
        let answer = match reply.error {
            Some(failure) => Err(PageError::Failed(failure)),
            None => Ok(reply.result.unwrap_or(Value::Null)),
        };
        waiting.send(answer).is_ok()
    }
}

// ---- the window -------------------------------------------------------------------------------------------------

/// What only the window can do. The app's is in [`webview`]; a test records.
pub trait Window: Send + Sync {
    /// The window as PNG bytes.
    fn screenshot(&self) -> Result<Vec<u8>, String>;
    /// Runs the menu item with `id`. `Ok(false)` says no item has it.
    fn menu(&self, id: &str) -> Result<bool, String>;
    /// Reloads the page.
    fn reload(&self) -> Result<(), String>;
    /// Ends the app.
    fn quit(&self) -> Result<(), String>;
}

// ---- the methods ------------------------------------------------------------------------------------------------

/// The ways a node is named, as params. Exactly one is given: `ref`, `role` (with `name`, which narrows it), `text` or
/// `testid`.
const TARGET_KEYS: [&str; 5] = ["ref", "role", "name", "text", "testid"];

/// The modifiers `drive.key` takes.
const MODS: [&str; 4] = ["Shift", "Control", "Alt", "Meta"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    None,
    Optional,
    Required,
}

#[derive(Clone, Copy)]
enum Field {
    /// A string, which may not be empty.
    Text,
    /// A string, which may be empty (what `drive.type` types: an empty one clears the field).
    AnyText,
    Bool,
    Mods,
    TimeoutMs,
}

/// What a method takes: a target, and these named params. `true` marks one that is required.
struct Spec {
    target: Target,
    fields: &'static [(&'static str, Field, bool)],
}

fn spec_of(name: &str) -> Option<Spec> {
    let (target, fields): (Target, &'static [(&'static str, Field, bool)]) = match name {
        method::SNAPSHOT | method::CONSOLE | method::SCREENSHOT | method::RELOAD | method::QUIT => {
            (Target::None, &[])
        }
        method::CLICK => (Target::Required, &[]),
        method::TYPE => (Target::Required, &[("value", Field::AnyText, true)]),
        method::KEY => (
            Target::Optional,
            &[("key", Field::Text, true), ("mods", Field::Mods, false)],
        ),
        method::WAIT_FOR => (
            Target::Required,
            &[
                ("gone", Field::Bool, false),
                ("timeout_ms", Field::TimeoutMs, false),
            ],
        ),
        method::MENU => (Target::None, &[("id", Field::Text, true)]),
        _ => return None,
    };
    Some(Spec { target, fields })
}

fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::new(rpc_code::INVALID_PARAMS, message)
}

/// Checks `params` against the table of `spec` and gives them as an object. A key the method does not take, a value
/// of the wrong type and a target that is not exactly one way of naming a node are each `INVALID_PARAMS`.
fn check_params(name: &str, spec: &Spec, params: &Value) -> Result<Map<String, Value>, RpcError> {
    let params = match params {
        Value::Null => Map::new(),
        Value::Object(map) => map.clone(),
        _ => return Err(invalid(format!("`{name}` takes params as an object"))),
    };
    let takes_target = spec.target != Target::None;
    for key in params.keys() {
        let known = (takes_target && TARGET_KEYS.contains(&key.as_str()))
            || spec.fields.iter().any(|(field, _, _)| field == key);
        if !known {
            return Err(invalid(format!("`{name}` does not take `{key}`")));
        }
    }
    for (field, kind, required) in spec.fields {
        match params.get(*field) {
            None if *required => return Err(invalid(format!("`{name}` needs `{field}`"))),
            None => {}
            Some(value) => check_field(name, field, *kind, value)?,
        }
    }
    if takes_target {
        check_target(name, spec.target, &params)?;
    }
    Ok(params)
}

fn check_field(name: &str, field: &str, kind: Field, value: &Value) -> Result<(), RpcError> {
    let bad = |what: &str| Err(invalid(format!("`{name}`: `{field}` must be {what}")));
    match kind {
        Field::Text if value.as_str().is_none_or(str::is_empty) => bad("a text that is not empty"),
        Field::AnyText if !value.is_string() => bad("a text"),
        Field::Bool if !value.is_boolean() => bad("true or false"),
        Field::TimeoutMs
            if !value
                .as_u64()
                .is_some_and(|ms| (1..=MAX_WAIT_MS).contains(&ms)) =>
        {
            bad(&format!("a number of milliseconds from 1 to {MAX_WAIT_MS}"))
        }
        Field::Mods => {
            let listed = value.as_array().is_some_and(|mods| {
                mods.iter()
                    .all(|m| m.as_str().is_some_and(|m| MODS.contains(&m)))
            });
            if listed {
                Ok(())
            } else {
                bad(&format!("a list of {}", MODS.join(", ")))
            }
        }
        _ => Ok(()),
    }
}

fn check_target(name: &str, need: Target, params: &Map<String, Value>) -> Result<(), RpcError> {
    for key in TARGET_KEYS {
        if params
            .get(key)
            .is_some_and(|v| v.as_str().is_none_or(str::is_empty))
        {
            return Err(invalid(format!(
                "`{name}`: `{key}` must be a text that is not empty"
            )));
        }
    }
    let has = |key: &str| params.contains_key(key);
    if has("name") && !has("role") {
        return Err(invalid(format!("`{name}`: `name` goes with `role`")));
    }
    let forms = [has("ref"), has("role"), has("text"), has("testid")]
        .into_iter()
        .filter(|given| *given)
        .count();
    match (need, forms) {
        (Target::Optional, 0) | (_, 1) => Ok(()),
        (_, 0) => Err(invalid(format!(
            "`{name}` needs a target: `ref`, `role` (with `name`), `text` or `testid`"
        ))),
        _ => Err(invalid(format!(
            "`{name}` takes one target: `ref`, `role` (with `name`), `text` or `testid`"
        ))),
    }
}

/// What [`Drive::handle`] decided: the answer, and whether the app is to end once it has been written.
pub struct Handled {
    pub response: Response,
    pub quit: bool,
}

/// The methods, over a page hop and a window.
pub struct Drive {
    hop: Arc<PageHop>,
    window: Arc<dyn Window>,
    paths: DaemonPaths,
    page_wait: Duration,
    shots: AtomicU64,
}

impl Drive {
    /// `root` is the daemon root: the drive file is in its `run` folder and screenshots go below it.
    pub fn new(hop: Arc<PageHop>, window: Arc<dyn Window>, root: &Path) -> Drive {
        Drive {
            hop,
            window,
            paths: DaemonPaths::under(root),
            page_wait: PAGE_WAIT,
            shots: AtomicU64::new(0),
        }
    }

    /// How long a call waits for the page (a test makes it short).
    pub fn with_page_wait(mut self, wait: Duration) -> Drive {
        self.page_wait = wait;
        self
    }

    /// One body: a JSON-RPC request, answered whatever it is.
    pub fn handle(&self, body: &[u8]) -> Handled {
        let answered = |response| Handled {
            response,
            quit: false,
        };
        let value: Value = match serde_json::from_slice(body) {
            Ok(value) => value,
            Err(error) => {
                let error = RpcError::new(
                    rpc_code::PARSE_ERROR,
                    format!("the body is not JSON: {error}"),
                );
                return answered(Response::failure(None, error));
            }
        };
        let request: RpcRequest = match serde_json::from_value(value) {
            Ok(request) => request,
            Err(error) => {
                let message = format!(
                    "the body is not one JSON-RPC 2.0 request with an id, a method and params ({error})"
                );
                return answered(Response::failure(
                    None,
                    RpcError::new(rpc_code::INVALID_REQUEST, message),
                ));
            }
        };
        let id: RequestId = request.id.clone();
        match self.run(&request.method, &request.params) {
            Ok(result) => Handled {
                response: Response::success(id, result),
                quit: request.method == method::QUIT,
            },
            Err(error) => answered(Response::failure(Some(id), error)),
        }
    }

    /// After the answer has been written: a `drive.quit` ends the app, and takes its file out of the run folder first,
    /// so nothing finds a port that is gone.
    pub fn finish(&self, handled: &Handled) {
        if !handled.quit {
            return;
        }
        let _ = std::fs::remove_file(self.paths.socket_dir.join(FILE_NAME));
        if let Err(why) = self.window.quit() {
            eprintln!("collide: dev-drive could not end the app: {why}");
        }
    }

    fn run(&self, name: &str, params: &Value) -> Result<Value, RpcError> {
        let spec = spec_of(name).ok_or_else(|| RpcError::method_not_found(name))?;
        let params = check_params(name, &spec, params)?;
        match name {
            method::SCREENSHOT => self.screenshot(),
            method::MENU => self.menu(&params),
            method::RELOAD => self
                .window
                .reload()
                .map(|()| json!({}))
                .map_err(window_failed),
            method::QUIT => Ok(json!({})),
            _ => self.page(name, params),
        }
    }

    fn page(&self, name: &str, params: Map<String, Value>) -> Result<Value, RpcError> {
        let mut within = self.page_wait;
        if name == method::WAIT_FOR {
            let wait = params
                .get("timeout_ms")
                .and_then(Value::as_u64)
                .unwrap_or(DEFAULT_WAIT_MS);
            within += Duration::from_millis(wait);
        }
        let short = name.strip_prefix("drive.").unwrap_or(name);
        let params = Value::Object(params);
        let mut answer = self.hop.call(short, params.clone(), within);
        // The first call after an idle spell may be lost on a window that was asleep. A call that only reads can be
        // sent once more and change nothing; one that acts is never sent twice, as the page may have done it.
        if reads(name) && matches!(answer, Err(PageError::Timeout(_))) {
            answer = self.hop.call(short, params, within);
        }
        answer.map_err(|error| match error {
            PageError::Timeout(within) => RpcError::new(
                code::PAGE_TIMEOUT,
                format!(
                    "the page did not answer `{name}` within {} ms",
                    within.as_millis()
                ),
            ),
            PageError::Gone(why) => RpcError::new(code::PAGE_GONE, why),
            PageError::Failed(failure) => RpcError::new(code::PAGE_FAILED, failure.message)
                .with_data(json!({ "kind": failure.kind })),
        })
    }

    fn menu(&self, params: &Map<String, Value>) -> Result<Value, RpcError> {
        let id = params["id"].as_str().unwrap_or_default();
        match self.window.menu(id) {
            Ok(true) => Ok(json!({ "id": id })),
            Ok(false) => Err(invalid(format!("no menu item has the id `{id}`"))),
            Err(why) => Err(window_failed(why)),
        }
    }

    /// Takes the window's image, checks that it is a PNG, writes it below the root and gives its path and size.
    fn screenshot(&self) -> Result<Value, RpcError> {
        // A read, so a failure is tried once more, as a read of the page is.
        let image = match self.window.screenshot() {
            Ok(image) => image,
            Err(_) => self.window.screenshot().map_err(window_failed)?,
        };
        let (width, height) = png_size(&image)
            .ok_or_else(|| window_failed("the window's image is not a PNG".to_string()))?;
        let dir = self
            .paths
            .socket_dir
            .parent()
            .unwrap_or(Path::new("/"))
            .join(SHOTS_DIR);
        check_socket_dir(&StdFs, daemon_uid(), &dir).map_err(|error| {
            window_failed(format!("the screenshot folder is not safe: {error}"))
        })?;
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis());
        let name = format!(
            "shot-{millis}-{}.png",
            self.shots.fetch_add(1, Ordering::SeqCst)
        );
        write_atomically(&dir, &name, &image, 0o600, |file| file)
            .map_err(|error| window_failed(format!("could not write the screenshot: {error}")))?;
        Ok(json!({
            "path": dir.join(&name),
            "bytes": image.len(),
            "width": width,
            "height": height,
        }))
    }
}

/// The methods that only read the page: a timeout of one is followed by one more try.
fn reads(name: &str) -> bool {
    matches!(name, method::SNAPSHOT | method::CONSOLE | method::WAIT_FOR)
}

fn window_failed(why: String) -> RpcError {
    RpcError::new(code::WINDOW_FAILED, why)
}

/// The width and height in a PNG's header, or `None` when the bytes do not start as a PNG.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if bytes.len() < 24 || bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let number =
        |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    Some((number(16), number(20)))
}

// ---- the listener -----------------------------------------------------------------------------------------------

/// A refused request.
struct Refusal {
    status: u16,
    message: String,
}

fn refuse(status: u16, message: impl Into<String>) -> Refusal {
    Refusal {
        status,
        message: message.into(),
    }
}

/// The value of a header that may be sent once.
fn single<'a>(request: &'a Request, name: &str) -> Result<Option<&'a str>, Refusal> {
    let mut found = request
        .headers
        .iter()
        .filter(|(header, _)| header == name)
        .map(|(_, value)| value.as_str());
    let first = found.next();
    if found.next().is_some() {
        return Err(refuse(
            400,
            format!("the {name} header was sent more than once"),
        ));
    }
    Ok(first)
}

/// The guards of the UI-tools endpoint, in its order: the `Host` and the `Origin`, the path, the token (compared with
/// [`tokens_match`], which does not end early), the method, the content type and the body's size.
fn guard(request: &Request, port: u16, token: &str) -> Result<(), Refusal> {
    let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    let host = single(request, "host")?.map(str::to_ascii_lowercase);
    if !host.as_ref().is_some_and(|host| hosts.contains(host)) {
        return Err(refuse(
            403,
            format!("the Host header must be {} or {}", hosts[0], hosts[1]),
        ));
    }
    if let Some(origin) = single(request, "origin")?.map(str::to_ascii_lowercase)
        && !hosts.iter().any(|host| origin == format!("http://{host}"))
    {
        return Err(refuse(
            403,
            "the Origin is not this listener: a web page cannot call it",
        ));
    }
    if request.path != RPC_PATH {
        return Err(refuse(404, format!("the only path is {RPC_PATH}")));
    }
    let given = match single(request, "authorization")?.and_then(|value| value.split_once(' ')) {
        Some((scheme, token)) if scheme.eq_ignore_ascii_case("bearer") => token.trim(),
        _ => "",
    };
    if given.is_empty() || !tokens_match(given, token) {
        return Err(refuse(
            401,
            "the token is missing or wrong: send the token of drive.json as `Authorization: Bearer <token>`",
        ));
    }
    if request.method != "POST" {
        return Err(refuse(405, "the listener takes POST only"));
    }
    let media = single(request, "content-type")?
        .and_then(|value| value.split(';').next())
        .map(|media| media.trim().to_ascii_lowercase());
    if media.as_deref() != Some("application/json") {
        return Err(refuse(415, "the content type must be application/json"));
    }
    if request.body.len() > MAX_BODY_BYTES {
        return Err(refuse(413, "the body is over the 1 MB limit"));
    }
    Ok(())
}

fn json_response(status: u16, response: &Response) -> HttpResponse {
    HttpResponse {
        status,
        headers: vec![("Content-Type".to_string(), "application/json".to_string())],
        body: serde_json::to_vec(response).expect("a JSON-RPC answer is JSON"),
    }
}

/// A running listener. Dropping it stops it, and waits for the thread that accepts.
pub struct DriveServer {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl DriveServer {
    /// Starts the listener when the root gate lets it ([`root_gate`]): binds 127.0.0.1 on a port the system picks,
    /// makes a token, writes the drive file, and accepts. The error says why it did not start, and nothing was
    /// written. The token is in the file and nowhere else: no log line holds it.
    pub fn start(root: Option<&str>, drive: Arc<Drive>, log: Log) -> Result<DriveServer, String> {
        let root = root_gate(root)?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|error| {
            format!("collide: dev-drive cannot listen on the loopback: {error}")
        })?;
        let port = listener
            .local_addr()
            .map_err(|error| format!("collide: dev-drive has no address: {error}"))?
            .port();
        let token = make_token()?;
        let file = DriveFile {
            port,
            token: token.clone(),
        };
        write_drive_file(&DaemonPaths::under(&root), &file)
            .map_err(|why| format!("collide: dev-drive could not write its file: {why}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let accepting = {
            let stop = Arc::clone(&stop);
            let log = Arc::clone(&log);
            thread::Builder::new()
                .name("collide-drive".into())
                .spawn(move || accept(&listener, &stop, &drive, port, &token, &log))
                .map_err(|error| format!("collide: dev-drive could not start: {error}"))?
        };
        log(&format!(
            "collide: dev-drive listens on 127.0.0.1:{port}; its port and token are in {}/run/{FILE_NAME}",
            root.display()
        ));
        Ok(DriveServer {
            port,
            stop,
            thread: Some(accepting),
        })
    }

    /// The port it listens on, on 127.0.0.1.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Waits for the thread that accepts, which ends only when the server is dropped: the app calls it and never
    /// returns.
    pub fn wait(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for DriveServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // `accept` blocks, so a connection to ourselves wakes it to look at the flag.
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            IO_WAIT,
        );
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn accept(
    listener: &TcpListener,
    stop: &AtomicBool,
    drive: &Arc<Drive>,
    port: u16,
    token: &str,
    log: &Log,
) {
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else { continue };
        let drive = Arc::clone(drive);
        let token = token.to_string();
        let spawned = thread::Builder::new()
            .name("collide-drive-call".into())
            .spawn(move || serve(stream, &drive, port, &token));
        if let Err(error) = spawned {
            log(&format!(
                "collide: dev-drive could not serve a connection: {error}"
            ));
        }
    }
}

/// One connection: read the request, guard it, hand its body to the drive, write the answer.
fn serve(mut stream: TcpStream, drive: &Drive, port: u16, token: &str) {
    let _ = stream.set_read_timeout(Some(IO_WAIT));
    let _ = stream.set_write_timeout(Some(IO_WAIT));
    // One byte more than the cap, so a body just over it is read and refused with its own text.
    let (answer, unread, handled) = match http::read_request(&mut stream, MAX_BODY_BYTES + 1) {
        Ok(request) => match guard(&request, port, token) {
            Ok(()) => {
                let handled = drive.handle(&request.body);
                (json_response(200, &handled.response), false, Some(handled))
            }
            Err(refusal) => (
                endpoint::refusal(refusal.status, &refusal.message),
                false,
                None,
            ),
        },
        Err(ReadError::TooLarge) => (
            endpoint::refusal(413, "the body is over the 1 MB limit"),
            true,
            None,
        ),
        Err(ReadError::Malformed) => (
            endpoint::refusal(400, "the request is not HTTP/1.1 that this listener reads"),
            true,
            None,
        ),
    };
    let _ = endpoint::write_answer(&mut stream, &answer);
    if unread {
        endpoint::drain(&mut stream);
    }
    if let Some(handled) = handled {
        drive.finish(&handled);
    }
}
