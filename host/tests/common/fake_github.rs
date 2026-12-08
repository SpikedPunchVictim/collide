//! A fake GitHub REST API on a loopback `TcpListener` for the tests of the built-in `collide/github` pack
//! (ts-0173-ku): it answers the scope check of a repository and the issues listing (`state`, `since`, `sort`,
//! `per_page`, `page`, with a `Link` header), and it fails on request. It answers only a request that carries
//! the fake token of [`super::fake_gh`]. It also answers the read of one issue (ts-0174-wf: the pack's watch asks it
//! of an issue that left a listing), with a 404, 410 or 301 on request. Nothing here reaches past this machine's
//! loopback.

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
    /// The paths asked for, each with its query.
    pub requests: Vec<String>,
    /// Answer every request with a 401, as a token that has expired does.
    pub reject_token: bool,
    /// What the read of one issue answers when the issue is not in the repository: `repo#number` (repo in lower case)
    /// to a status, 301 for a transfer (with a `location`), 410 for a deleted one. Absent is a 404.
    pub gone: BTreeMap<String, u16>,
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
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        if line.to_ascii_lowercase().starts_with("authorization:") {
            authorized = line.trim_end().ends_with(&format!("Bearer {FAKE_TOKEN}"));
        }
    }
    let target = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    let (status, headers, body) = {
        let mut state = state.lock().unwrap();
        state.requests.push(target.clone());
        answer(&state, &target, authorized, port)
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
