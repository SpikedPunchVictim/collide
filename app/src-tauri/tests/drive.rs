//! The dev drive channel's listener (ts-0225-sz), over a real loopback socket and a fake page hop. No window opens and
//! no app starts: the page's answer is a thread of the test, and the window is a recording fake.
//!
//! The rules: a socket binds 127.0.0.1 on a port the system picks. Nothing here reads an environment variable: the
//! root gate takes the variable's value as an argument, and every path is below the test's own temp root. The wait for
//! a silent page is short and set by the test, so no test waits 10 s.

#![cfg(feature = "dev-drive")]

mod common;

use collide_app::drive::{
    Drive, DriveFile, DriveServer, PageCall, PageFailure, PageHop, PageReply, Window, code, method,
    root_gate,
};
use collide_app::endpoint::Log;
use common::{TempRoot, wait_until};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_millis(300);

// ---- fakes ------------------------------------------------------------------------------------------------------

/// A window that keeps what it was asked and answers as a test says.
#[derive(Default)]
struct FakeWindow {
    image: Mutex<Option<Result<Vec<u8>, String>>>,
    known_menu: Mutex<Vec<String>>,
    menus: Mutex<Vec<String>>,
    reloads: AtomicUsize,
    quits: AtomicUsize,
    /// How many images were asked for, and whether the first of them fails.
    shots: AtomicUsize,
    first_shot_fails: AtomicBool,
}

impl Window for FakeWindow {
    fn screenshot(&self) -> Result<Vec<u8>, String> {
        let taken = self.shots.fetch_add(1, Ordering::SeqCst);
        if taken == 0 && self.first_shot_fails.load(Ordering::SeqCst) {
            return Err("WebKit gave no image within 20 s".into());
        }
        self.image
            .lock()
            .unwrap()
            .clone()
            .unwrap_or_else(|| Err("no image set".into()))
    }

    fn menu(&self, id: &str) -> Result<bool, String> {
        self.menus.lock().unwrap().push(id.to_string());
        Ok(self
            .known_menu
            .lock()
            .unwrap()
            .iter()
            .any(|known| known == id))
    }

    fn reload(&self) -> Result<(), String> {
        self.reloads.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn quit(&self) -> Result<(), String> {
        self.quits.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// What the fake page does with a call.
type Answer = Box<dyn Fn(&PageCall) -> Option<PageReply> + Send + Sync>;

/// The calls the page was sent, and how it answers: a thread replies, as the page's `drive_reply` does, or nothing
/// does.
struct FakePage {
    calls: Arc<Mutex<Vec<PageCall>>>,
}

fn hop_with(answer: Answer) -> (Arc<PageHop>, FakePage) {
    let calls: Arc<Mutex<Vec<PageCall>>> = Arc::default();
    let hop: Arc<Mutex<Option<Arc<PageHop>>>> = Arc::default();
    let seen = Arc::clone(&calls);
    let target = Arc::clone(&hop);
    let emit = move |call: &PageCall| {
        seen.lock().unwrap().push(call.clone());
        if let Some(reply) = answer(call) {
            let target = Arc::clone(&target);
            thread::spawn(move || {
                let hop = target.lock().unwrap().clone().expect("the hop is set");
                hop.reply(reply);
            });
        }
        Ok(())
    };
    let made = Arc::new(PageHop::new(Box::new(emit)));
    *hop.lock().unwrap() = Some(Arc::clone(&made));
    made.set_ready(true);
    (made, FakePage { calls })
}

fn ok(call: &PageCall, result: Value) -> Option<PageReply> {
    Some(PageReply {
        id: call.id,
        result: Some(result),
        error: None,
    })
}

impl FakePage {
    fn sent(&self) -> Vec<PageCall> {
        self.calls.lock().unwrap().clone()
    }
}

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl Lines {
    fn sink(&self) -> Log {
        let lines = Arc::clone(&self.0);
        Arc::new(move |line| lines.lock().unwrap().push(line.to_string()))
    }
}

/// A listener started under a temp root, over a fake page and a fake window. The server is the first field.
struct World {
    server: DriveServer,
    root: TempRoot,
    window: Arc<FakeWindow>,
    page: FakePage,
    hop: Arc<PageHop>,
    file: DriveFile,
}

fn world(answer: Answer) -> World {
    world_waiting(answer, SHORT)
}

/// As [`world`], with `wait` as how long a call waits for the page.
fn world_waiting(answer: Answer, wait: Duration) -> World {
    let root = TempRoot::new();
    let window = Arc::new(FakeWindow::default());
    let (hop, page) = hop_with(answer);
    let drive = Drive::new(Arc::clone(&hop), window.clone(), root.path()).with_page_wait(wait);
    let text = root.path().to_str().unwrap().to_string();
    let server = DriveServer::start(Some(&text), Arc::new(drive), Lines::default().sink())
        .expect("it starts");
    let file = read_file(&root);
    World {
        server,
        root,
        window,
        page,
        hop,
        file,
    }
}

fn read_file(root: &TempRoot) -> DriveFile {
    let text =
        std::fs::read_to_string(root.paths().socket_dir.join("drive.json")).expect("drive.json");
    serde_json::from_str(&text).expect("drive.json is {port, token}")
}

fn silent() -> Answer {
    Box::new(|_| None)
}

/// A page whose first call is lost, as one is that wakes slowly, and that answers every call after it.
fn first_is_lost() -> Answer {
    let seen = AtomicUsize::new(0);
    Box::new(move |call| {
        if seen.fetch_add(1, Ordering::SeqCst) == 0 {
            None
        } else {
            ok(call, json!({ "echo": call.method }))
        }
    })
}

fn echo() -> Answer {
    Box::new(|call| ok(call, json!({ "echo": call.method, "params": call.params })))
}

// ---- a client ---------------------------------------------------------------------------------------------------

struct Answered {
    status: u16,
    body: Value,
}

/// One raw request. `head` lines are added after the request line, each ending the line; the body follows.
fn raw(port: u16, request_line: &str, head: &[String], body: &[u8]) -> Answered {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let mut text = format!("{request_line}\r\n");
    for line in head {
        text.push_str(line);
        text.push_str("\r\n");
    }
    text.push_str("\r\n");
    stream.write_all(text.as_bytes()).unwrap();
    stream.write_all(body).unwrap();
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    let text = String::from_utf8_lossy(&answer).into_owned();
    let status = text
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    let body = text
        .split_once("\r\n\r\n")
        .map(|(_, body)| body)
        .unwrap_or_default();
    Answered {
        status,
        body: serde_json::from_str(body).unwrap_or(Value::Null),
    }
}

fn headers(port: u16, token: Option<&str>) -> Vec<String> {
    let mut head = vec![
        format!("Host: 127.0.0.1:{port}"),
        "Content-Type: application/json".to_string(),
    ];
    if let Some(token) = token {
        head.push(format!("Authorization: Bearer {token}"));
    }
    head
}

fn post(world: &World, body: &[u8]) -> Answered {
    let port = world.server.port();
    let mut head = headers(port, Some(&world.file.token));
    head.push(format!("Content-Length: {}", body.len()));
    raw(port, "POST /rpc HTTP/1.1", &head, body)
}

fn rpc(world: &World, method: &str, params: Value) -> Answered {
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    post(world, body.to_string().as_bytes())
}

fn error_code(answered: &Answered) -> i64 {
    answered.body["error"]["code"].as_i64().unwrap_or(0)
}

// ---- the root gate and the file ---------------------------------------------------------------------------------

#[test]
fn without_the_root_variable_the_gate_says_why_and_starts_nothing() {
    for unset in [None, Some("")] {
        let why = root_gate(unset).unwrap_err();
        assert!(why.contains("COLLIDE_DAEMON_ROOT"), "{why}");
        assert!(why.contains("not set"), "{why}");
    }
    assert_eq!(root_gate(Some("/tmp/x")).unwrap(), PathBuf::from("/tmp/x"));
}

#[test]
fn a_start_with_no_root_makes_no_listener_and_writes_no_file() {
    let root = TempRoot::new();
    let window = Arc::new(FakeWindow::default());
    let (hop, _page) = hop_with(silent());
    let drive = Arc::new(Drive::new(hop, window, root.path()));
    let lines = Lines::default();
    for unset in [None, Some("")] {
        let started = DriveServer::start(unset, Arc::clone(&drive), lines.sink());
        assert!(started.is_err());
    }
    assert!(
        !root.paths().socket_dir.exists(),
        "the run folder is not even made"
    );
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn the_file_is_in_the_run_folder_with_the_port_and_a_token_and_mode_0600() {
    let world = world(silent());
    let dir = world.root.paths().socket_dir;
    let file = dir.join("drive.json");
    assert_eq!(
        std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let value: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["port", "token"]);
    assert_eq!(world.file.port, world.server.port());
    assert_eq!(world.file.token.len(), 64);
    assert!(world.file.token.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn each_start_makes_its_own_token() {
    let first = world(silent());
    let second = world(silent());
    assert_ne!(first.file.token, second.file.token);
}

#[test]
fn a_run_folder_that_is_not_private_refuses_the_start_and_writes_nothing() {
    let root = TempRoot::new();
    let dir = root.paths().socket_dir;
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    let (hop, _page) = hop_with(silent());
    let drive = Arc::new(Drive::new(
        hop,
        Arc::new(FakeWindow::default()),
        root.path(),
    ));
    let text = root.path().to_str().unwrap().to_string();
    let started = DriveServer::start(Some(&text), drive, Lines::default().sink());
    assert!(started.is_err());
    assert!(!dir.join("drive.json").exists());
}

// ---- the guards -------------------------------------------------------------------------------------------------

fn nothing_reached_the_page(world: &World) {
    assert_eq!(
        world.page.sent().len(),
        0,
        "a refused request reached the page"
    );
    assert_eq!(world.window.quits.load(Ordering::SeqCst), 0);
}

#[test]
fn a_call_without_the_token_or_with_a_wrong_one_is_refused() {
    let world = world(echo());
    let port = world.server.port();
    let body = br#"{"jsonrpc":"2.0","id":1,"method":"drive.snapshot"}"#;
    let mut none = headers(port, None);
    none.push(format!("Content-Length: {}", body.len()));
    assert_eq!(raw(port, "POST /rpc HTTP/1.1", &none, body).status, 401);
    for wrong in [
        "nope",
        "",
        &"0".repeat(64),
        &format!("{}x", world.file.token),
    ] {
        let mut head = headers(port, Some(wrong));
        head.push(format!("Content-Length: {}", body.len()));
        assert_eq!(
            raw(port, "POST /rpc HTTP/1.1", &head, body).status,
            401,
            "{wrong}"
        );
    }
    let mut basic = headers(port, None);
    basic.push(format!("Authorization: Basic {}", world.file.token));
    basic.push(format!("Content-Length: {}", body.len()));
    assert_eq!(raw(port, "POST /rpc HTTP/1.1", &basic, body).status, 401);
    nothing_reached_the_page(&world);
}

#[test]
fn a_foreign_host_or_origin_is_refused_and_the_endpoints_own_are_taken() {
    let world = world(echo());
    let port = world.server.port();
    let body = br#"{"jsonrpc":"2.0","id":1,"method":"drive.snapshot"}"#;
    let with = |host: &str, origin: Option<&str>| {
        let mut head = vec![
            format!("Host: {host}"),
            "Content-Type: application/json".to_string(),
            format!("Authorization: Bearer {}", world.file.token),
            format!("Content-Length: {}", body.len()),
        ];
        if let Some(origin) = origin {
            head.push(format!("Origin: {origin}"));
        }
        raw(port, "POST /rpc HTTP/1.1", &head, body).status
    };
    assert_eq!(with("evil.example", None), 403);
    assert_eq!(with(&format!("127.0.0.1:{}", port + 1), None), 403);
    assert_eq!(
        with(&format!("127.0.0.1:{port}"), Some("http://evil.example")),
        403
    );
    assert_eq!(with(&format!("127.0.0.1:{port}"), Some("null")), 403);
    nothing_reached_the_page(&world);
    assert_eq!(with(&format!("127.0.0.1:{port}"), None), 200);
    assert_eq!(with(&format!("localhost:{port}"), None), 200);
    assert_eq!(
        with(
            &format!("127.0.0.1:{port}"),
            Some(&format!("http://127.0.0.1:{port}"))
        ),
        200
    );
}

#[test]
fn a_header_sent_twice_a_wrong_method_a_wrong_path_and_a_wrong_type_are_refused() {
    let world = world(echo());
    let port = world.server.port();
    let body = br#"{"jsonrpc":"2.0","id":1,"method":"drive.snapshot"}"#;
    let length = format!("Content-Length: {}", body.len());
    let mut twice = headers(port, Some(&world.file.token));
    twice.push(format!("Host: 127.0.0.1:{port}"));
    twice.push(length.clone());
    assert_eq!(raw(port, "POST /rpc HTTP/1.1", &twice, body).status, 400);

    let mut get = headers(port, Some(&world.file.token));
    get.push(length.clone());
    assert_eq!(raw(port, "GET /rpc HTTP/1.1", &get, body).status, 405);
    assert_eq!(raw(port, "POST /other HTTP/1.1", &get, body).status, 404);
    assert_eq!(
        raw(port, "POST /rpc/extra HTTP/1.1", &get, body).status,
        404
    );

    let plain = vec![
        format!("Host: 127.0.0.1:{port}"),
        "Content-Type: text/plain".to_string(),
        format!("Authorization: Bearer {}", world.file.token),
        length,
    ];
    assert_eq!(raw(port, "POST /rpc HTTP/1.1", &plain, body).status, 415);
    nothing_reached_the_page(&world);
}

#[test]
fn a_body_over_the_cap_is_refused_and_never_read_by_the_drive() {
    let world = world(echo());
    let body = vec![b' '; collide_app::drive::MAX_BODY_BYTES + 1];
    assert_eq!(post(&world, &body).status, 413);
    nothing_reached_the_page(&world);
    // At the cap the body is read, and it is not a request.
    let at = vec![b' '; collide_app::drive::MAX_BODY_BYTES];
    assert_eq!(error_code(&post(&world, &at)), -32700);
}

// ---- JSON-RPC ---------------------------------------------------------------------------------------------------

#[test]
fn a_body_that_is_not_json_is_a_parse_error_with_a_null_id() {
    let world = world(echo());
    let answered = post(&world, b"{nope");
    assert_eq!(answered.status, 200);
    assert_eq!(error_code(&answered), -32700);
    assert_eq!(answered.body["id"], Value::Null);
    assert_eq!(answered.body["jsonrpc"], "2.0");
    nothing_reached_the_page(&world);
}

#[test]
fn json_that_is_not_a_request_is_an_invalid_request() {
    let world = world(echo());
    for body in [
        r#"[]"#,
        r#"[{"jsonrpc":"2.0","id":1,"method":"drive.snapshot"}]"#,
        r#"{"jsonrpc":"1.0","id":1,"method":"drive.snapshot"}"#,
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","method":"drive.snapshot"}"#,
        r#""drive.snapshot""#,
    ] {
        let answered = post(&world, body.as_bytes());
        assert_eq!(error_code(&answered), -32600, "{body}");
    }
    nothing_reached_the_page(&world);
}

#[test]
fn an_unknown_method_is_a_method_not_found_and_there_is_no_eval() {
    let world = world(echo());
    for name in [
        "drive.eval",
        "drive.evaluate",
        "drive.script",
        "drive.",
        "snapshot",
        "rpc",
    ] {
        let answered = rpc(&world, name, json!({ "script": "1" }));
        assert_eq!(error_code(&answered), -32601, "{name}");
    }
    nothing_reached_the_page(&world);
}

#[test]
fn params_that_do_not_fit_the_method_are_invalid_params_and_never_reach_the_page() {
    let world = world(echo());
    let bad: &[(&str, Value)] = &[
        (method::CLICK, json!({})),
        (method::CLICK, json!({ "ref": "e1", "text": "Ask" })),
        (method::CLICK, json!({ "role": "button", "testid": "ask" })),
        (method::CLICK, json!({ "name": "Ask" })),
        (
            method::CLICK,
            json!({ "role": "button", "script": "alert(1)" }),
        ),
        (method::CLICK, json!({ "ref": "" })),
        (method::CLICK, json!({ "ref": 4 })),
        (method::CLICK, json!([1])),
        (method::TYPE, json!({ "role": "textbox" })),
        (method::TYPE, json!({ "value": "x" })),
        (method::TYPE, json!({ "role": "textbox", "value": 3 })),
        (method::KEY, json!({})),
        (method::KEY, json!({ "key": "" })),
        (method::KEY, json!({ "key": "a", "mods": ["Hyper"] })),
        (method::KEY, json!({ "key": "a", "mods": "Shift" })),
        (method::WAIT_FOR, json!({})),
        (method::WAIT_FOR, json!({ "text": "x", "timeout_ms": 0 })),
        (
            method::WAIT_FOR,
            json!({ "text": "x", "timeout_ms": 120_001 }),
        ),
        (method::WAIT_FOR, json!({ "text": "x", "gone": "yes" })),
        (method::MENU, json!({})),
        (method::MENU, json!({ "id": "" })),
        (method::SNAPSHOT, json!({ "deep": true })),
        (method::CONSOLE, json!(["x"])),
        (method::RELOAD, json!({ "hard": true })),
        (method::SCREENSHOT, json!({ "path": "/etc/passwd" })),
        (method::QUIT, json!({ "code": 1 })),
    ];
    for (name, params) in bad {
        let answered = rpc(&world, name, params.clone());
        assert_eq!(error_code(&answered), -32602, "{name} {params}");
    }
    nothing_reached_the_page(&world);
    assert_eq!(world.window.reloads.load(Ordering::SeqCst), 0);
    assert!(world.window.menus.lock().unwrap().is_empty());
}

#[test]
fn a_call_with_no_params_reads_them_as_empty() {
    let world = world(echo());
    let body = br#"{"jsonrpc":"2.0","id":"a","method":"drive.snapshot"}"#;
    let answered = post(&world, body);
    assert_eq!(answered.body["id"], "a");
    assert_eq!(answered.body["result"]["echo"], "snapshot");
}

// ---- the page hop -----------------------------------------------------------------------------------------------

#[test]
fn each_page_method_is_sent_to_the_page_by_its_short_name_with_its_params() {
    let world = world(echo());
    let cases: &[(&str, Value)] = &[
        (method::SNAPSHOT, json!({})),
        (method::CLICK, json!({ "role": "button", "name": "Ask" })),
        (
            method::TYPE,
            json!({ "role": "textbox", "name": "Ask", "value": "hi" }),
        ),
        (method::KEY, json!({ "key": "Enter", "mods": ["Shift"] })),
        (
            method::WAIT_FOR,
            json!({ "text": "Done", "gone": true, "timeout_ms": 1500 }),
        ),
        (method::CONSOLE, json!({})),
    ];
    for (name, params) in cases {
        let answered = rpc(&world, name, params.clone());
        assert_eq!(answered.status, 200);
        assert_eq!(answered.body["id"], 7);
        assert_eq!(
            answered.body["result"]["echo"],
            name.trim_start_matches("drive.")
        );
        assert_eq!(answered.body["result"]["params"], *params, "{name}");
    }
    let sent = world.page.sent();
    assert_eq!(sent.len(), cases.len());
    let mut ids: Vec<u64> = sent.iter().map(|call| call.id).collect();
    ids.dedup();
    assert_eq!(ids.len(), cases.len(), "each call has its own id");
    assert!(ids.iter().all(|id| *id != collide_app::drive::READY_ID));
}

#[test]
fn a_failure_the_page_reports_is_a_page_failed_error_with_its_kind() {
    let world = world(Box::new(|call| {
        Some(PageReply {
            id: call.id,
            result: None,
            error: Some(PageFailure {
                kind: "no_match".into(),
                message: "no node has the role button and the name Ask".into(),
            }),
        })
    }));
    let answered = rpc(
        &world,
        method::CLICK,
        json!({ "role": "button", "name": "Ask" }),
    );
    assert_eq!(error_code(&answered), code::PAGE_FAILED);
    assert_eq!(answered.body["error"]["data"]["kind"], "no_match");
    assert!(
        answered.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no node has the role button")
    );
}

#[test]
fn a_page_that_stays_silent_is_a_page_timeout_error() {
    let world = world(silent());
    let answered = rpc(&world, method::CLICK, json!({ "role": "button" }));
    assert_eq!(answered.status, 200);
    assert_eq!(error_code(&answered), code::PAGE_TIMEOUT);
    assert_eq!(world.page.sent().len(), 1, "the call was sent once");
}

/// Each method that reads, with params it takes. The `wait_for` is short: a silent page is waited for twice.
fn reads() -> [(&'static str, Value); 3] {
    [
        (method::SNAPSHOT, json!({})),
        (method::CONSOLE, json!({})),
        (
            method::WAIT_FOR,
            json!({ "role": "button", "timeout_ms": 1 }),
        ),
    ]
}

/// Each page method that acts, with params it takes.
fn acts() -> [(&'static str, Value); 3] {
    [
        (method::CLICK, json!({ "role": "button" })),
        (method::TYPE, json!({ "role": "textbox", "value": "x" })),
        (method::KEY, json!({ "key": "Enter" })),
    ]
}

#[test]
fn a_read_that_times_out_is_sent_once_more_and_answers_on_the_second_try() {
    for (name, params) in reads() {
        let world = world(first_is_lost());
        let answered = rpc(&world, name, params);
        assert_eq!(answered.body["result"]["echo"], name[6..], "{name}");
        assert_eq!(world.page.sent().len(), 2, "{name} was sent twice");
    }
}

#[test]
fn a_read_that_times_out_twice_is_a_page_timeout_after_two_sends_and_no_more() {
    for (name, params) in reads() {
        let world = world(silent());
        let answered = rpc(&world, name, params);
        assert_eq!(error_code(&answered), code::PAGE_TIMEOUT, "{name}");
        assert_eq!(world.page.sent().len(), 2, "{name} was sent twice");
    }
}

#[test]
fn a_call_that_acts_and_times_out_is_never_sent_again() {
    for (name, params) in acts() {
        let world = world(silent());
        let answered = rpc(&world, name, params);
        assert_eq!(error_code(&answered), code::PAGE_TIMEOUT, "{name}");
        assert_eq!(world.page.sent().len(), 1, "{name} was sent once");
    }
}

#[test]
fn a_read_the_page_fails_is_not_sent_again() {
    let world = world(Box::new(|call| {
        Some(PageReply {
            id: call.id,
            result: None,
            error: Some(PageFailure {
                kind: "no_match".into(),
                message: "no node".into(),
            }),
        })
    }));
    let answered = rpc(&world, method::WAIT_FOR, json!({ "role": "button" }));
    assert_eq!(error_code(&answered), code::PAGE_FAILED);
    assert_eq!(world.page.sent().len(), 1);
}

#[test]
fn a_screenshot_that_fails_is_taken_once_more() {
    let world = world(silent());
    world.window.first_shot_fails.store(true, Ordering::SeqCst);
    *world.window.image.lock().unwrap() = Some(Ok(png_head(3, 2)));
    let answered = rpc(&world, method::SCREENSHOT, json!({}));
    assert_eq!(answered.body["result"]["width"], 3, "{}", answered.body);
    assert_eq!(world.window.shots.load(Ordering::SeqCst), 2);
}

#[test]
fn a_late_reply_and_a_reply_to_no_call_are_ignored() {
    let world = world(silent());
    let answered = rpc(&world, method::SNAPSHOT, json!({}));
    assert_eq!(error_code(&answered), code::PAGE_TIMEOUT);
    let late = world.page.sent()[0].id;
    let reply = |id| PageReply {
        id,
        result: Some(json!({})),
        error: None,
    };
    assert!(!world.hop.reply(reply(late)), "the call timed out");
    assert!(!world.hop.reply(reply(9_999)), "no call has this id");
}

#[test]
fn a_page_that_goes_while_a_call_waits_answers_the_call_at_once() {
    // The wait is longer than the test's own deadline, so only the page's going can end the call.
    let world = world_waiting(silent(), Duration::from_secs(60));
    let hop = Arc::clone(&world.hop);
    let sent = Arc::clone(&world.page.calls);
    let closer = thread::spawn(move || {
        wait_until("the page is sent the call", WAIT, || {
            !sent.lock().unwrap().is_empty()
        });
        hop.page_gone("the page reloaded");
    });
    let started = std::time::Instant::now();
    let answered = rpc(&world, method::SNAPSHOT, json!({}));
    closer.join().unwrap();
    assert_eq!(error_code(&answered), code::PAGE_GONE);
    assert!(
        answered.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("page reloaded")
    );
    assert!(started.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_page_whose_driver_is_not_listening_is_page_gone_until_it_says_it_is() {
    let world = world(echo());
    world.hop.set_ready(false);
    let answered = rpc(&world, method::SNAPSHOT, json!({}));
    assert_eq!(error_code(&answered), code::PAGE_GONE);
    assert!(
        answered.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("not listening")
    );
    assert_eq!(
        world.page.sent().len(),
        0,
        "nothing is sent to a page that is not listening"
    );
    let hop = Arc::clone(&world.hop);
    let waker = thread::spawn(move || hop.set_ready(true));
    let answered = rpc(&world, method::SNAPSHOT, json!({}));
    waker.join().unwrap();
    // The call either began before the page was ready and waited for it, or after: both end in the page's answer.
    assert!(
        answered.body["result"].is_object() || error_code(&answered) == code::PAGE_GONE,
        "{}",
        answered.body
    );
}

// ---- the window's methods ---------------------------------------------------------------------------------------

/// A PNG's signature and an IHDR chunk for an image `width` by `height`: all the drive reads of an image.
fn png_head(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes
}

#[test]
fn a_screenshot_is_written_under_the_root_with_mode_0600_and_its_path_is_returned() {
    let world = world(silent());
    let image = png_head(3, 2);
    *world.window.image.lock().unwrap() = Some(Ok(image.clone()));
    let first = rpc(&world, method::SCREENSHOT, json!({}));
    let second = rpc(&world, method::SCREENSHOT, json!({}));
    let path =
        |answered: &Answered| PathBuf::from(answered.body["result"]["path"].as_str().unwrap());
    let (one, two) = (path(&first), path(&second));
    assert_ne!(one, two);
    for file in [&one, &two] {
        assert!(file.starts_with(world.root.path()), "{}", file.display());
        assert_eq!(file.extension().unwrap(), "png");
        assert_eq!(std::fs::read(file).unwrap(), image);
        assert_eq!(
            std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert_eq!(
        std::fs::metadata(one.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    let result = &first.body["result"];
    assert_eq!(result["bytes"], image.len());
    assert_eq!(
        (result["width"].as_u64(), result["height"].as_u64()),
        (Some(3), Some(2))
    );
}

#[test]
fn a_screenshot_the_window_cannot_take_is_a_window_failed_error() {
    let world = world(silent());
    *world.window.image.lock().unwrap() = Some(Err("WebKit gave no image".into()));
    let answered = rpc(&world, method::SCREENSHOT, json!({}));
    assert_eq!(error_code(&answered), code::WINDOW_FAILED);
    assert!(
        answered.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("WebKit gave no image")
    );
    let not_a_png = {
        *world.window.image.lock().unwrap() = Some(Ok(b"not an image".to_vec()));
        rpc(&world, method::SCREENSHOT, json!({}))
    };
    assert_eq!(error_code(&not_a_png), code::WINDOW_FAILED);
}

#[test]
fn a_menu_item_is_run_by_its_id_and_an_unknown_id_is_invalid_params() {
    let world = world(silent());
    world
        .window
        .known_menu
        .lock()
        .unwrap()
        .push("start-with-defaults".into());
    let ran = rpc(&world, method::MENU, json!({ "id": "start-with-defaults" }));
    assert_eq!(ran.body["result"]["id"], "start-with-defaults");
    let unknown = rpc(&world, method::MENU, json!({ "id": "no-such-item" }));
    assert_eq!(error_code(&unknown), -32602);
    assert!(
        unknown.body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no-such-item")
    );
    assert_eq!(
        *world.window.menus.lock().unwrap(),
        ["start-with-defaults", "no-such-item"]
    );
}

#[test]
fn reload_asks_the_window_and_quit_answers_first_and_then_ends_the_app() {
    let world = world(silent());
    let reloaded = rpc(&world, method::RELOAD, json!({}));
    assert_eq!(reloaded.body["result"], json!({}));
    assert_eq!(world.window.reloads.load(Ordering::SeqCst), 1);
    assert_eq!(world.window.quits.load(Ordering::SeqCst), 0);
    let quit = rpc(&world, method::QUIT, json!({}));
    assert_eq!(quit.status, 200);
    assert_eq!(quit.body["result"], json!({}));
    wait_until("the app is asked to end", WAIT, || {
        world.window.quits.load(Ordering::SeqCst) == 1
    });
}
