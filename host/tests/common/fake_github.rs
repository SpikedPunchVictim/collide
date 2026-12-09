//! A fake GitHub REST API on a loopback `TcpListener` for the tests of the built-in `collide/github` pack
//! (ts-0173-ku): it answers the scope check of a repository and the issues listing (`state`, `since`, `sort`,
//! `per_page`, `page`, with a `Link` header), and it fails on request. It answers only a request that carries
//! the fake token of [`super::fake_gh`]. It also answers the read of one issue (ts-0174-wf: the pack's watch asks it
//! of an issue that left a listing), with a 404, 410 or 301 on request. It takes the writes of the pack's `setStatus`
//! and `comment` (ts-0175-gz: a PATCH of an issue's state and a POST of a comment), changes what it serves and gives
//! the issue a newer `updated_at`, and it logs every request with its method and body, so that a test can tell that
//! a request never came. It also answers GraphQL for one GitHub Project (ts-0312-ge, ts-0298-qa): `ProjectLookup`,
//! `ProjectItems`, `ProjectItem`, `IssueItems` and the `SetStatus` mutation, from the hand-written shapes of the
//! pack's own fake (`packs/github/test/support/fake-github.ts`, copied here, not shared). It keeps the items and
//! the Status field, takes the mutation and logs it, lets a test change or remove an item behind the daemon's back,
//! and can serve a classic token without the `project` scope. Nothing here reaches past this machine's loopback.

use super::fake_gh::FAKE_TOKEN;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// What the fake serves; a test changes it while the daemon runs.
#[derive(Default)]
pub struct State {
    /// The issues and pull requests of each repository by name (any case), as GitHub's issues endpoint sends them.
    pub repos: BTreeMap<String, Vec<Value>>,
    /// Answer every issues listing with this status (the scope check still answers), for an unreadable repository.
    pub issues_status: Option<u16>,
    /// Every request, oldest first, with its method and the JSON body of a write.
    pub requests: Vec<Request>,
    /// The comments POSTed, in order: the repository as the request spelled it, the issue number and the text.
    pub comments: Vec<(String, u32, String)>,
    /// Answer every PATCH and POST with this status and message, for a write that GitHub refuses.
    pub fail_write: Option<(u16, String)>,
    /// Once set, the next GET of one issue is answered as it is and then the issue is edited on GitHub, as someone
    /// does between a command's read and its write. Cleared by that GET.
    pub edit_after_next_read: bool,
    /// The time of the last write in epoch seconds, so that each write is a new version.
    last_write: u64,
    /// Answer every request with a 401, as a token that has expired does.
    pub reject_token: bool,
    /// What the read of one issue answers when the issue is not in the repository: `repo#number` (repo in lower case)
    /// to a status, 301 for a transfer (with a `location`), 410 for a deleted one. Absent is a 404.
    pub gone: BTreeMap<String, u16>,
    /// Answer as GitHub does a classic token without the `repo` scope that asks for a private repository: 404 with the
    /// token's scopes in `X-OAuth-Scopes`, for the repository and for its issues (ts-0176-ds, ts-0290-dy).
    pub scope_missing: bool,
    /// The one GitHub Project the fake serves over GraphQL, `acme/projects/3`; `None` answers no project
    /// (ts-0312-ge).
    pub project: Option<Project>,
    /// The scopes the token has, as `X-OAuth-Scopes` says them on a GraphQL answer; `None` is `repo, project`. A
    /// classic token without `project` or `read:project` gets `INSUFFICIENT_SCOPES` from `ProjectLookup`.
    pub token_scopes: Option<String>,
    /// Every `SetStatus` mutation that was applied to an item, oldest first.
    pub project_writes: Vec<ProjectWrite>,
}

/// One `SetStatus` the fake applied: the ids the mutation carried.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectWrite {
    pub project: String,
    pub item: String,
    pub field: String,
    pub option: String,
}

/// The Project the fake serves: the options of its `Status` field as `(id, name)` and its items as the
/// `nodes` of GitHub's `items` (see [`project_issue_item`]).
#[derive(Clone, Debug)]
pub struct Project {
    pub options: Vec<(String, String)>,
    pub items: Vec<Value>,
}

/// The id the fake gives its Project, and the id of its Status field.
const PROJECT_ID: &str = "PVT_kwDOAcme01";
const FIELD_ID: &str = "PVTSSF_status01";

/// An item that holds a draft, numbered `n`: no association, so core counts it untrusted.
pub fn draft_item(number: u32, status: Option<&str>, options: &[(String, String)]) -> Value {
    let held = status.map(|name| {
        let id = options
            .iter()
            .find(|(_, option)| option == name)
            .map_or("opt_unknown", |(id, _)| id.as_str());
        json!({ "name": name, "optionId": id })
    });
    json!({
        "id": format!("PVTI_draft{number:04}"),
        "updatedAt": "2026-11-05T09:00:00Z",
        "fieldValueByName": held,
        "content": {
            "__typename": "DraftIssue",
            "title": format!("Draft {number}"),
            "body": null,
            "creator": { "login": "octocat" },
        },
    })
}

/// Replaces in `target` what `change` names, an object inside an object by key, anything else whole.
fn merge(target: &mut Value, change: &Value) {
    match (target.as_object_mut(), change.as_object()) {
        (Some(target), Some(change)) => {
            for (key, value) in change {
                merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        _ => *target = change.clone(),
    }
}

/// An item that holds the issue `acme/edge#number`, with the Status option `status` (`None`: no value).
pub fn project_issue_item(
    number: u32,
    status: Option<&str>,
    options: &[(String, String)],
) -> Value {
    let held = status.map(|name| {
        let id = options
            .iter()
            .find(|(_, option)| option == name)
            .map_or("opt_unknown", |(id, _)| id.as_str());
        json!({ "name": name, "optionId": id })
    });
    json!({
        "id": format!("PVTI_item{number:02}"),
        "updatedAt": "2026-11-02T10:00:00Z",
        "fieldValueByName": held,
        "content": {
            "__typename": "Issue",
            "number": number,
            "title": format!("Issue {number}"),
            "body": "An issue",
            "state": "OPEN",
            "stateReason": null,
            "updatedAt": "2026-11-02T10:00:00Z",
            "closedAt": null,
            "url": format!("https://github.com/acme/edge/issues/{number}"),
            "author": { "login": "octocat" },
            "authorAssociation": "MEMBER",
            "labels": { "nodes": [] },
            "assignees": { "nodes": [] },
            "repository": { "nameWithOwner": "acme/edge" },
        },
    })
}

/// One request the fake took.
#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    /// The path with its query.
    pub path: String,
    /// The JSON body of a write; `None` when there was none.
    pub body: Option<Value>,
}

impl State {
    /// How many requests came with `method`.
    pub fn count(&self, method: &str) -> usize {
        self.requests
            .iter()
            .filter(|request| request.method == method)
            .count()
    }

    /// How many `mutation` operations came over GraphQL, applied or not.
    pub fn mutations_asked(&self) -> usize {
        self.requests
            .iter()
            .filter(|request| request.path == "/graphql")
            .filter(|request| {
                request
                    .body
                    .as_ref()
                    .and_then(|body| body["query"].as_str())
                    .is_some_and(|query| query.trim_start().starts_with("mutation"))
            })
            .count()
    }

    /// The time of a write as a version: now, to the second, and later than the write before.
    fn stamp(&mut self) -> String {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        self.last_write = now.max(self.last_write + 1);
        iso(self.last_write)
    }

    /// Changes the item `id` as someone else would, behind the daemon's back: what `change` names replaces what the
    /// item has (an object inside by key), and its `updatedAt` is a new version unless `change` gives one.
    pub fn change_item(&mut self, id: &str, change: &Value) {
        let stamped = self.stamp();
        let project = self.project.as_mut().expect("the fake serves a project");
        let item = project
            .items
            .iter_mut()
            .find(|item| item["id"] == id)
            .unwrap_or_else(|| panic!("the fake has no item {id}"));
        item["updatedAt"] = json!(stamped);
        merge(item, change);
    }

    /// Takes the item `id` out of the project, as a person does who removes it there.
    pub fn remove_item(&mut self, id: &str) {
        let project = self.project.as_mut().expect("the fake serves a project");
        let before = project.items.len();
        project.items.retain(|item| item["id"] != id);
        assert!(project.items.len() < before, "the fake has no item {id}");
    }

    /// The Status option name of the item `id`, as the fake holds it now.
    pub fn item_status(&self, id: &str) -> Option<String> {
        let project = self.project.as_ref()?;
        let item = project.items.iter().find(|item| item["id"] == id)?;
        item["fieldValueByName"]["name"]
            .as_str()
            .map(str::to_string)
    }

    /// The requests that are not a GET, as `METHOD path`, oldest first.
    pub fn writes(&self) -> Vec<String> {
        self.requests
            .iter()
            .filter(|request| request.method != "GET")
            .map(|request| format!("{} {}", request.method, request.path))
            .collect()
    }
}

pub struct FakeApi {
    port: u16,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl FakeApi {
    pub fn start() -> FakeApi {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let state = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (served, stopping) = (state.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(stream) = stream {
                    serve(stream, &served, port);
                }
            }
        });
        FakeApi {
            port,
            state,
            stop,
            thread: Some(thread),
        }
    }

    /// `http://127.0.0.1:<port>`: what the `apiUrl` setting is.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

impl Drop for FakeApi {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop so it sees the flag.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// An issue (or pull request, when `pull` is true) of `repo`, as the issues endpoint sends it.
pub fn issue(
    repo: &str,
    number: u32,
    closed_at: Option<&str>,
    association: &str,
    pull: bool,
) -> Value {
    let kind = if pull { "pull" } else { "issues" };
    let mut value = json!({
        "id": number,
        "number": number,
        "title": format!("Issue {number}"),
        "state": if closed_at.is_some() { "closed" } else { "open" },
        "state_reason": if closed_at.is_some() { json!("completed") } else { Value::Null },
        "user": { "login": format!("user-{association}") },
        "author_association": association,
        "labels": [],
        "assignees": [],
        "created_at": "2026-11-01T10:00:00Z",
        "updated_at": closed_at.unwrap_or("2026-11-02T10:00:00Z"),
        "closed_at": closed_at,
        "html_url": format!("https://github.com/{repo}/{kind}/{number}"),
        "body": "Made-up body.",
    });
    if pull {
        value["pull_request"] =
            json!({ "url": format!("https://api.github.com/repos/{repo}/pulls/{number}") });
    }
    value
}

/// An ISO time `days_ago` days before now, as GitHub writes one.
pub fn days_ago(days: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    iso(now - days * 86_400)
}

/// Seconds since the epoch as `YYYY-MM-DDTHH:MM:SSZ` (the civil-from-days method).
fn iso(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%' && at + 2 < bytes.len())
            .then(|| u8::from_str_radix(&text[at + 1..at + 3], 16).ok())
            .flatten();
        if let Some(byte) = escaped {
            out.push(byte);
            at += 3;
            continue;
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serve(stream: TcpStream, state: &Mutex<State>, port: u16) {
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).unwrap_or(0) == 0 {
        return;
    }
    let mut authorized = false;
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("authorization:") {
            authorized = line.trim_end().ends_with(&format!("Bearer {FAKE_TOKEN}"));
        }
        if let Some(value) = lower.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut sent = vec![0u8; length];
    if length > 0 && reader.read_exact(&mut sent).is_err() {
        return;
    }
    let method = first.split_whitespace().next().unwrap_or("GET").to_string();
    let target = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    let body_sent: Option<Value> = serde_json::from_slice(&sent).ok();
    let (status, headers, body) = {
        let mut state = state.lock().unwrap();
        state.requests.push(Request {
            method: method.clone(),
            path: target.clone(),
            body: body_sent.clone(),
        });
        match method.as_str() {
            "POST" if target.split('?').next() == Some("/graphql") => {
                graphql(&mut state, authorized, body_sent.as_ref())
            }
            "PATCH" | "POST" => write(&mut state, &method, &target, authorized, body_sent),
            _ => {
                let answered = answer(&state, &target, authorized, port);
                if state.edit_after_next_read && answered.0 == 200 {
                    edit_issue_in(&mut state, &target);
                }
                answered
            }
        }
    };
    let mut stream = stream;
    let mut head =
        format!("HTTP/1.1 {status} X\r\ncontent-type: application/json\r\nconnection: close\r\n");
    head.push_str("x-ratelimit-remaining: 4999\r\nx-ratelimit-reset: 1893456000\r\n");
    for header in headers {
        head.push_str(&format!("{header}\r\n"));
    }
    head.push_str(&format!("content-length: {}\r\n\r\n", body.len()));
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Both);
    let mut rest = Vec::new();
    let _ = reader.read_to_end(&mut rest);
}

/// `POST /graphql`: `ProjectLookup`, `ProjectItems`, `ProjectItem`, `IssueItems` and the `SetStatus` mutation of the
/// fake's Project, the only operations it knows. Any other operation is a 500, so that a test sees a request it did
/// not plan for.
fn graphql(
    state: &mut State,
    authorized: bool,
    body: Option<&Value>,
) -> (u16, Vec<String>, String) {
    let scopes = state
        .token_scopes
        .clone()
        .unwrap_or_else(|| "repo, project".to_string());
    let headers = vec![format!("x-oauth-scopes: {scopes}")];
    if !authorized || state.reject_token {
        let said = json!({ "message": "Bad credentials" }).to_string();
        return (401, Vec::new(), said);
    }
    let query = body.and_then(|body| body["query"].as_str()).unwrap_or("");
    let variables = body.map_or(Value::Null, |body| body["variables"].clone());
    if state.project.is_none() {
        let said = json!({ "message": "the fake serves no project" }).to_string();
        return (500, Vec::new(), said);
    }
    let answer = if query.contains("query ProjectLookup") {
        lookup(state, &scopes, &variables)
    } else if query.contains("query ProjectItems") {
        items_page(state)
    } else if query.contains("query ProjectItem(") {
        one_item(state, &variables)
    } else if query.contains("query IssueItems") {
        issue_items(state, &variables)
    } else if query.contains("mutation SetStatus") {
        set_status(state, &variables)
    } else {
        let said =
            json!({ "message": "the fake has no answer for this GraphQL operation" }).to_string();
        return (500, Vec::new(), said);
    };
    (200, headers, answer.to_string())
}

/// A token reads Projects with `project` or `read:project`.
fn reads_projects(scopes: &str) -> bool {
    scopes
        .split(',')
        .map(str::trim)
        .any(|scope| scope == "project" || scope == "read:project")
}

/// `ProjectLookup`: the org side holds the project and the user side is null with a `NOT_FOUND` error, as GitHub
/// answers a query that asks both. A classic token without a Projects scope gets `INSUFFICIENT_SCOPES`.
fn lookup(state: &State, scopes: &str, variables: &Value) -> Value {
    if !reads_projects(scopes) {
        let message = "Your token has not been granted the required scopes to execute this query. The 'title' \
                       field requires one of the following scopes: ['read:project'], but your token has only \
                       been granted the: ['repo'] scopes.";
        return json!({
            "data": { "user": null, "organization": null },
            "errors": [{ "type": "INSUFFICIENT_SCOPES", "message": message, "path": ["user"] }],
        });
    }
    let project = state.project.as_ref().expect("checked by the caller");
    let options: Vec<Value> = project
        .options
        .iter()
        .map(|(id, name)| json!({ "id": id, "name": name }))
        .collect();
    let held = json!({
        "id": PROJECT_ID,
        "title": "Edge board",
        "field": {
            "__typename": "ProjectV2SingleSelectField",
            "id": FIELD_ID,
            "name": variables["field"],
            "options": options,
        },
    });
    json!({
        "data": { "user": null, "organization": { "projectV2": held } },
        "errors": [{
            "type": "NOT_FOUND",
            "message": "Could not resolve to a User with the login of 'acme'.",
            "path": ["user"],
        }],
    })
}

/// `ProjectItems`: every item on one page, each with the project that holds it.
fn items_page(state: &State) -> Value {
    let project = state.project.as_ref().expect("checked by the caller");
    let nodes: Vec<Value> = project
        .items
        .iter()
        .map(|item| {
            let mut node = item.clone();
            node["project"] = json!({ "id": PROJECT_ID });
            node
        })
        .collect();
    let page = json!({ "pageInfo": { "hasNextPage": false, "endCursor": null }, "nodes": nodes });
    json!({ "data": { "node": { "items": page } } })
}

fn not_found_node(id: &Value) -> Value {
    let message = format!(
        "Could not resolve to a node with the global id '{}'.",
        id.as_str().unwrap_or("")
    );
    json!({
        "data": { "node": null },
        "errors": [{ "type": "NOT_FOUND", "message": message, "path": ["node"] }],
    })
}

/// `ProjectItem`: one item by its node id, with the project that holds it; null (and `NOT_FOUND`) for one that is
/// not there.
fn one_item(state: &State, variables: &Value) -> Value {
    let project = state.project.as_ref().expect("checked by the caller");
    match project
        .items
        .iter()
        .find(|item| item["id"] == variables["item"])
    {
        Some(found) => {
            let mut node = found.clone();
            node["project"] = json!({ "id": PROJECT_ID });
            json!({ "data": { "node": node } })
        }
        None => not_found_node(&variables["item"]),
    }
}

/// `IssueItems`: an issue as the item that holds it has it, and each item of the project that holds it; null for an
/// issue no item holds.
fn issue_items(state: &State, variables: &Value) -> Value {
    let project = state.project.as_ref().expect("checked by the caller");
    let wanted = format!(
        "{}/{}",
        variables["owner"].as_str().unwrap_or(""),
        variables["name"].as_str().unwrap_or("")
    );
    let mut content = Value::Null;
    let mut held = Vec::new();
    for item in &project.items {
        let same = item["content"]["number"] == variables["number"]
            && item["content"]["repository"]["nameWithOwner"]
                .as_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(&wanted));
        if same {
            content = item["content"].clone();
            let mut head = item.clone();
            head.as_object_mut()
                .expect("an item is an object")
                .remove("content");
            head["project"] = json!({ "id": PROJECT_ID });
            held.push(head);
        }
    }
    if !content.is_null() {
        content["projectItems"] = json!({ "nodes": held });
    }
    json!({ "data": { "repository": { "issueOrPullRequest": content } } })
}

/// `SetStatus`: the item then holds the option and has a new `updatedAt`; the write is logged. An id that is not
/// there is a `NOT_FOUND` error with no data.
fn set_status(state: &mut State, variables: &Value) -> Value {
    let text = |name: &str| variables[name].as_str().unwrap_or("").to_string();
    let stamped = state.stamp();
    let project = state.project.as_mut().expect("checked by the caller");
    let option = project
        .options
        .iter()
        .find(|(id, _)| *id == text("option"))
        .cloned();
    let item = project
        .items
        .iter_mut()
        .find(|item| item["id"] == variables["item"]);
    let (Some((id, name)), Some(item)) = (option, item) else {
        let message = format!(
            "Could not resolve to a node with the global id '{}'.",
            text("item")
        );
        return json!({
            "data": null,
            "errors": [{
                "type": "NOT_FOUND",
                "message": message,
                "path": ["updateProjectV2ItemFieldValue"],
            }],
        });
    };
    item["fieldValueByName"] = json!({ "name": name, "optionId": id });
    item["updatedAt"] = json!(stamped);
    let changed = item["id"].clone();
    state.project_writes.push(ProjectWrite {
        project: text("project"),
        item: text("item"),
        field: text("field"),
        option: text("option"),
    });
    json!({ "data": { "updateProjectV2ItemFieldValue": { "projectV2Item": { "id": changed } } } })
}

/// Gives the issue that `target` names (`/repos/<name>/issues/<n>`) a newer `updated_at`, and clears
/// `edit_after_next_read`. A target that names no one issue is left alone and the flag stays.
fn edit_issue_in(state: &mut State, target: &str) {
    let path = target.split('?').next().unwrap_or(target);
    let Some((name, number)) = path
        .strip_prefix("/repos/")
        .and_then(|rest| rest.split_once("/issues/"))
        .and_then(|(name, number)| Some((name, number.parse::<u32>().ok()?)))
    else {
        return;
    };
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        .max(state.last_write + 1);
    let Some(found) = state
        .repos
        .iter_mut()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .and_then(|(_, all)| all.iter_mut().find(|issue| issue["number"] == number))
    else {
        return;
    };
    found["updated_at"] = json!(iso(at));
    state.last_write = at;
    state.edit_after_next_read = false;
}

/// The answer to a PATCH of an issue or a POST of a comment, which changes what the fake serves.
fn write(
    state: &mut State,
    method: &str,
    target: &str,
    authorized: bool,
    body: Option<Value>,
) -> (u16, Vec<String>, String) {
    let error = |status: u16, message: &str| {
        (
            status,
            Vec::new(),
            json!({ "message": message }).to_string(),
        )
    };
    if !authorized || state.reject_token {
        return error(401, "Bad credentials");
    }
    if let Some((status, message)) = &state.fail_write {
        return error(*status, message);
    }
    let path = target.split('?').next().unwrap_or(target);
    let Some((name, tail)) = path
        .strip_prefix("/repos/")
        .and_then(|rest| rest.split_once("/issues/"))
    else {
        return error(404, "Not Found");
    };
    let (number, comments) = match tail.strip_suffix("/comments") {
        Some(number) => (number, true),
        None => (tail, false),
    };
    let Ok(number) = number.parse::<u32>() else {
        return error(404, "Not Found");
    };
    let spelled = name.to_string();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let at = now.max(state.last_write + 1);
    let Some(found) = state
        .repos
        .iter_mut()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .and_then(|(_, all)| all.iter_mut().find(|issue| issue["number"] == number))
    else {
        return error(404, "Not Found");
    };
    let body = body.unwrap_or(Value::Null);
    if comments && method == "POST" {
        let Some(text) = body["body"].as_str().filter(|text| !text.is_empty()) else {
            return error(422, "Validation Failed");
        };
        found["updated_at"] = json!(iso(at));
        let text = text.to_string();
        state.last_write = at;
        state.comments.push((spelled, number, text.clone()));
        (
            201,
            Vec::new(),
            json!({ "id": 1, "body": text }).to_string(),
        )
    } else if !comments && method == "PATCH" {
        match body["state"].as_str() {
            Some("closed") => {
                found["state"] = json!("closed");
                found["state_reason"] = body["state_reason"].clone();
                found["closed_at"] = json!(iso(at));
            }
            Some("open") => {
                found["state"] = json!("open");
                found["state_reason"] = body["state_reason"].clone();
                found["closed_at"] = Value::Null;
            }
            _ => return error(422, "Validation Failed"),
        }
        found["updated_at"] = json!(iso(at));
        let answered = found.to_string();
        state.last_write = at;
        (200, Vec::new(), answered)
    } else {
        error(404, "Not Found")
    }
}

fn answer(state: &State, target: &str, authorized: bool, port: u16) -> (u16, Vec<String>, String) {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let error = |status: u16, message: &str| {
        (
            status,
            Vec::new(),
            json!({ "message": message }).to_string(),
        )
    };
    if !authorized || state.reject_token {
        return error(401, "Bad credentials");
    }
    let Some(rest) = path.strip_prefix("/repos/") else {
        return error(404, "Not Found");
    };
    let (name, issues, one) = match rest.split_once("/issues") {
        Some((name, "")) => (name, true, None),
        Some((name, tail)) => match tail.strip_prefix('/').and_then(|n| n.parse::<u32>().ok()) {
            Some(number) => (name, true, Some(number)),
            None => return error(404, "Not Found"),
        },
        None => (rest, false, None),
    };
    let Some((full, all)) = state
        .repos
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
    else {
        return error(404, "Not Found");
    };
    if state.scope_missing {
        return (
            404,
            vec!["x-oauth-scopes: read:org".to_string()],
            json!({ "message": "Not Found" }).to_string(),
        );
    }
    if !issues {
        let body = json!({ "full_name": full, "private": false, "has_issues": true });
        return (
            200,
            vec!["x-oauth-scopes: repo".to_string()],
            body.to_string(),
        );
    }
    if let Some(status) = state.issues_status {
        return error(status, "Forbidden");
    }
    if let Some(number) = one {
        if let Some(found) = all.iter().find(|issue| issue["number"] == number) {
            return (200, Vec::new(), found.to_string());
        }
        return match state
            .gone
            .get(&format!("{}#{number}", name.to_ascii_lowercase()))
        {
            Some(301) => (
                301,
                vec![format!(
                    "location: http://127.0.0.1:{port}/repositories/1/issues/{number}"
                )],
                String::new(),
            ),
            Some(410) => error(410, "Gone"),
            _ => error(404, "Not Found"),
        };
    }
    let params: BTreeMap<String, String> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (key.to_string(), decode(value)))
        .collect();
    let wanted = params.get("state").map_or("open", String::as_str);
    let since = params.get("since");
    let mut chosen: Vec<&Value> = all
        .iter()
        .filter(|issue| wanted == "all" || issue["state"] == wanted)
        .filter(|issue| {
            since.is_none_or(|since| issue["updated_at"].as_str().unwrap_or("") >= since.as_str())
        })
        .collect();
    chosen.sort_by(|a, b| b["updated_at"].as_str().cmp(&a["updated_at"].as_str()));
    let per_page: usize = params
        .get("per_page")
        .and_then(|value| value.parse().ok())
        .unwrap_or(30)
        .min(100);
    let page: usize = params
        .get("page")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let last = chosen.len().div_ceil(per_page).max(1);
    let items: Vec<&Value> = chosen
        .into_iter()
        .skip((page - 1) * per_page)
        .take(per_page)
        .collect();
    let mut headers = Vec::new();
    if page < last {
        let others: Vec<String> = query
            .split('&')
            .filter(|pair| !pair.starts_with("page="))
            .map(str::to_string)
            .collect();
        let base = format!(
            "http://127.0.0.1:{port}/repos/{name}/issues?{}",
            others.join("&")
        );
        headers.push(format!(
            "link: <{base}&page={}>; rel=\"next\", <{base}&page={last}>; rel=\"last\"",
            page + 1
        ));
    }
    (200, headers, serde_json::to_string(&items).unwrap())
}
