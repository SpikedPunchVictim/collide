//! `collide runs`, `collide start` and `collide queue` (ts-0503-cp): what the window shows of runs and of what waits for
//! a person, and starting tasks of the board, for a person in a terminal and for an agent.
//!
//! ```text
//! collide runs [--live | --finished] [--json]
//! collide runs <run> [show | output | diff [<path>] | wait [--timeout <secs>]] [--json]
//! collide start <task>... [--workflow <pack/name>] [--profile <name>] [--budget <usd>] [--away] [--json]
//! collide accept <run> [--json]
//! collide queue [<run>] [--json]
//! ```
//!
//! `--json` prints the daemon's own answer, whose shape is in `schemas/`. A run's agent may read all of this and start
//! nothing: the daemon refuses it. Nothing here answers the Queue: `accept` asks, and the person's click in the app
//! merges. It exits with 12, as a person-only op of `collide task` does.
//!
//! **`wait`** ends with the run's own exit code: 0 it ended, 7 it failed, 8 it was stopped, 9 it waits for a person, and
//! 13 the time ran out with the run still going.
//!
//! **`start`** starts one run for each task, in the order given, and stops at the first the daemon refuses: the runs it
//! started by then go on, and are printed.

use crate::call_cli::exit_of;
use crate::config_cli::open_board;
use crate::daemon::DaemonPaths;
use crate::launch::ensure_running_from_cli;
use crate::owner_client::{ClientError, OwnerClient};
use crate::run_cli::{final_code, is_final, state_words};
use crate::task_cli::ambiguous_message;
use crate::task_cli::exit;
use collide_core::agent::AgentEvent;
use collide_core::owner::{
    QueueItem, QueueListParams, QueueListResult, RunAskAcceptParams, RunAskAcceptResult,
    RunDiffParams, RunDiffResult, RunGetParams, RunGetResult, RunListParams, RunListResult,
    RunOutputParams, RunOutputResult, RunScope, RunStartResult, RunSummary,
    SessionQueueAddParams, SessionQueueDoneParams, SessionQueueEntry, SessionQueueEntryResult,
    SessionQueueListParams, SessionQueueListResult, SessionQueueNextParams, SessionQueueNextResult,
    SessionQueueStatus, TaskListResult,
};
use collide_core::short_id::{Lookup, resolve};
use collide_core::state::RunState;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

pub const USAGE: &str = "\
usage: collide runs [--live | --finished] [--json]
       collide runs <run> [show | output | diff [<path>] | wait [--timeout <secs>]] [--json]
       collide start <task>... [--workflow <pack/name>] [--profile <name>] [--budget <usd>] [--away] [--json]
       collide accept <run> [--json]
       collide queue [<run>] [--json]
       collide queue add [--task <task>] [<text>...] [--json]
       collide queue next [--json]
       collide queue done [<id>] [--json]
       collide queue list [--json]";

/// How often `wait` asks for the run.
const POLL: Duration = Duration::from_millis(500);
/// How long `start` waits for the board's first listing.
const SETTLE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq)]
enum Asked {
    List(RunScope),
    Show(String),
    Output(String),
    Diff(String, Option<String>),
    Wait(String, Option<Duration>),
    Start(Vec<String>, Value),
    Accept(String),
    Queue(Option<String>),
    SessionQueueAdd { task: Option<String>, text: String },
    SessionQueueNext,
    SessionQueueDone(Option<String>),
    SessionQueueList,
}

/// Takes `flag` out of `words`; true when it was there.
fn take(words: &mut Vec<String>, flag: &str) -> bool {
    let before = words.len();
    words.retain(|word| word != flag);
    words.len() != before
}

/// Takes `flag` and the word after it out of `words`.
fn take_value(words: &mut Vec<String>, flag: &str) -> Result<Option<String>, String> {
    let Some(at) = words.iter().position(|word| word == flag) else {
        return Ok(None);
    };
    if at + 1 >= words.len() {
        return Err(format!("{flag} needs a value"));
    }
    words.remove(at);
    Ok(Some(words.remove(at)))
}

/// Reads the arguments after `word`. The error is the message to print with the usage.
fn parse(word: &str, args: &[String]) -> Result<(Asked, bool), String> {
    let mut words = args.to_vec();
    let as_json = take(&mut words, "--json");
    let asked = match word {
        "start" => parse_start(&mut words)?,
        "accept" => match &words[..] {
            [run] => Asked::Accept(run.clone()),
            _ => return Err("name one run".to_string()),
        },
        "queue" => parse_queue(&mut words)?,
        _ => parse_runs(&mut words)?,
    };
    match words.iter().find(|word| word.starts_with("--")) {
        Some(option) => Err(format!("unknown option `{option}`")),
        None => Ok((asked, as_json)),
    }
}

fn parse_queue(words: &mut Vec<String>) -> Result<Asked, String> {
    let Some(first) = words.first().cloned() else {
        return Ok(Asked::Queue(None));
    };
    match first.as_str() {
        "add" => {
            words.remove(0);
            let task = take_value(words, "--task")?
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(option) = words.iter().find(|word| word.starts_with("--")) {
                return Err(format!("unknown option `{option}`"));
            }
            let text = words.join(" ").trim().to_string();
            if task.is_none() && text.is_empty() {
                return Err("give --task <task> or text for the entry".to_string());
            }
            words.clear();
            Ok(Asked::SessionQueueAdd { task, text })
        }
        "next" => {
            words.remove(0);
            if let Some(option) = words.iter().find(|word| word.starts_with("--")) {
                return Err(format!("unknown option `{option}`"));
            }
            if !words.is_empty() {
                return Err("queue next takes no session or extra arguments".to_string());
            }
            Ok(Asked::SessionQueueNext)
        }
        "done" => {
            words.remove(0);
            if let Some(option) = words.iter().find(|word| word.starts_with("--")) {
                return Err(format!("unknown option `{option}`"));
            }
            let id = match &words[..] {
                [] => None,
                [id] => Some(id.clone()),
                _ => return Err("queue done takes at most one entry id".to_string()),
            };
            words.clear();
            Ok(Asked::SessionQueueDone(id))
        }
        "list" => {
            words.remove(0);
            if let Some(option) = words.iter().find(|word| word.starts_with("--")) {
                return Err(format!("unknown option `{option}`"));
            }
            if !words.is_empty() {
                return Err("queue list takes no session or extra arguments".to_string());
            }
            Ok(Asked::SessionQueueList)
        }
        _ => match &words[..] {
            [run] => Ok(Asked::Queue(Some(run.clone()))),
            _ => Err("name one run, or use add, next, done, or list".to_string()),
        },
    }
}

fn parse_start(words: &mut Vec<String>) -> Result<Asked, String> {
    let mut options = json!({});
    if let Some(workflow) = take_value(words, "--workflow")? {
        options["workflow"] = json!(workflow);
    }
    if let Some(profile) = take_value(words, "--profile")? {
        if profile.trim().is_empty() {
            return Err("--profile needs a profile name".to_string());
        }
        options["profile"] = json!(profile);
    }
    if let Some(budget) = take_value(words, "--budget")? {
        let usd: f64 = budget
            .parse()
            .map_err(|_| format!("--budget {budget:?} is not a number of dollars"))?;
        options["budget_usd"] = json!(usd);
    }
    if take(words, "--away") {
        options["presence"] = json!("absent");
    }
    if words.is_empty() {
        return Err("name the tasks to start".to_string());
    }
    Ok(Asked::Start(words.clone(), options))
}

fn parse_runs(words: &mut Vec<String>) -> Result<Asked, String> {
    let live = take(words, "--live");
    let finished = take(words, "--finished");
    let timeout = take_value(words, "--timeout")?
        .map(|secs| {
            secs.parse()
                .map(Duration::from_secs)
                .map_err(|_| format!("--timeout {secs:?} is not a whole number of seconds"))
        })
        .transpose()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let asked = match (&words[..], live, finished) {
        ([], true, true) => return Err("--live and --finished do not go together".to_string()),
        ([], true, false) => Asked::List(RunScope::Live),
        ([], false, true) => Asked::List(RunScope::Finished),
        ([], false, false) => Asked::List(RunScope::All),
        (_, true, _) | (_, _, true) => return Err("--live and --finished are for the list".into()),
        ([run] | [run, "show"], ..) => Asked::Show(run.to_string()),
        ([run, "output"], ..) => Asked::Output(run.to_string()),
        ([run, "diff"], ..) => Asked::Diff(run.to_string(), None),
        ([run, "diff", path], ..) => Asked::Diff(run.to_string(), Some(path.to_string())),
        ([run, "wait"], ..) => Asked::Wait(run.to_string(), timeout),
        _ => return Err(format!("cannot read `{}`", words.join(" "))),
    };
    if timeout.is_some() && !matches!(asked, Asked::Wait(..)) {
        return Err("--timeout is for `wait`".to_string());
    }
    Ok(asked)
}

/// A connection, where the output goes, and whether it is JSON.
struct Session<'a> {
    client: OwnerClient,
    out: &'a mut dyn Write,
    as_json: bool,
}

/// What went wrong: the exit code and the message.
type Failed = (u8, String);

impl Session<'_> {
    fn call<P: Serialize, R: DeserializeOwned>(
        &mut self,
        method: &str,
        params: &P,
    ) -> Result<R, Failed> {
        self.client.call(method, params, None).map_err(failed)
    }

    /// Prints `answer` as JSON, or `text` of it.
    fn print<T: Serialize>(&mut self, answer: &T, text: impl FnOnce(&T) -> String) {
        let text = if self.as_json {
            format!(
                "{}\n",
                serde_json::to_value(answer).expect("an answer is JSON")
            )
        } else {
            text(answer)
        };
        let _ = self.out.write_all(text.as_bytes());
    }

    fn get(&mut self, run: &str) -> Result<RunGetResult, Failed> {
        self.call(
            "run.get",
            &RunGetParams {
                run: run.to_string(),
            },
        )
    }

    fn queue(
        &mut self,
        board: Option<String>,
        run: Option<String>,
    ) -> Result<QueueListResult, Failed> {
        self.call(
            "queue.list",
            &QueueListParams {
                board,
                run,
                kinds: Vec::new(),
            },
        )
    }
}

fn failed(error: ClientError) -> Failed {
    (exit_of(&error), error.to_string())
}

/// `text` on one line, with nothing a terminal would act on: what an agent wrote is not Collide's.
fn one_line(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    line.trim_end().to_string()
}

fn run_line(run: &RunSummary) -> String {
    let tasks: Vec<&str> = run.tasks.iter().map(|task| task.key.as_str()).collect();
    format!(
        "{}  {}  {}  {}\n",
        run.id,
        state_words(&run.state),
        run.workflow,
        tasks.join(" ")
    )
}

fn run_text(run: &RunGetResult) -> String {
    let mut text = run_line(&run.summary);
    for phase in &run.summary.phases {
        let state = match (phase.started_ms, phase.ended_ms) {
            (_, Some(_)) => "over",
            (Some(_), None) => "going",
            (None, None) => "not started",
        };
        let spend = phase
            .spend_usd
            .map(|usd| format!("  ${usd:.4}"))
            .unwrap_or_default();
        text.push_str(&format!(
            "  {} (round {}): {state}{spend}\n",
            phase.name, phase.round
        ));
    }
    text
}

fn event_line(phase: &str, event: &AgentEvent) -> Option<String> {
    let text = match event {
        AgentEvent::Message { text } => one_line(text),
        AgentEvent::ToolCall { tool, input, .. } => {
            let input = input.as_ref().map(Value::to_string).unwrap_or_default();
            one_line(&format!("[{}] {input}", tool.as_deref().unwrap_or("tool")))
        }
        AgentEvent::FinalReport { text, .. } => format!("report: {}", one_line(text)),
        _ => return None,
    };
    Some(format!("{phase}: {text}\n"))
}

fn diff_text(diff: &RunDiffResult) -> String {
    if let Some(patch) = &diff.patch {
        let patch = serde_json::to_value(patch).expect("a patch is JSON");
        return patch["text"]
            .as_str()
            .map_or_else(|| format!("{patch:#}\n"), str::to_string);
    }
    let mut text = String::new();
    for file in &diff.files {
        let count = |n: Option<u32>| n.map_or("-".to_string(), |n| n.to_string());
        text.push_str(&format!(
            "+{} -{}  {}\n",
            count(file.additions),
            count(file.deletions),
            file.path
        ));
    }
    if diff.more > 0 {
        text.push_str(&format!("and {} more files\n", diff.more));
    }
    text
}

fn queue_text(items: &[QueueItem]) -> String {
    if items.is_empty() {
        return "nothing waits for a person\n".to_string();
    }
    items
        .iter()
        .map(|item| {
            format!(
                "{}  {}  {}\n",
                item.id,
                item.run.as_deref().unwrap_or("-"),
                one_line(&item.title)
            )
        })
        .collect()
}

fn session_queue_status_word(status: SessionQueueStatus) -> &'static str {
    match status {
        SessionQueueStatus::Queued => "queued",
        SessionQueueStatus::InProgress => "in progress",
        SessionQueueStatus::Done => "done",
    }
}

fn session_queue_entry_line(entry: &SessionQueueEntry) -> String {
    let task = entry.task.as_deref().unwrap_or("-");
    let text = one_line(&entry.text);
    if text.is_empty() {
        format!(
            "{}  {}  {}\n",
            entry.id,
            session_queue_status_word(entry.status),
            one_line(task)
        )
    } else {
        format!(
            "{}  {}  {}  {text}\n",
            entry.id,
            session_queue_status_word(entry.status),
            one_line(task)
        )
    }
}

fn session_queue_list_text(listed: &SessionQueueListResult) -> String {
    if listed.entries.is_empty() {
        return "session queue is empty\n".to_string();
    }
    listed
        .entries
        .iter()
        .map(session_queue_entry_line)
        .collect()
}

/// Every entry of every phase of `run`, a page at a time.
fn output(session: &mut Session, run: &str) -> Result<(), Failed> {
    let phases = session.get(run)?.summary.phases;
    let mut all = Vec::new();
    for phase in phases.iter().filter(|phase| phase.started_ms.is_some()) {
        let mut from = Some(0);
        while from.is_some() {
            let page: RunOutputResult = session.call(
                "run.output",
                &RunOutputParams {
                    run: run.to_string(),
                    phase: phase.name.clone(),
                    instance: None,
                    from,
                    before: None,
                    limit: None,
                },
            )?;
            // A page with nothing in it ends the walk whatever it says is next.
            from = page.next.filter(|_| !page.entries.is_empty());
            all.extend(
                page.entries
                    .into_iter()
                    .map(|entry| (phase.name.clone(), entry)),
            );
        }
    }
    let answer: Vec<Value> = all
        .iter()
        .map(|(phase, entry)| json!({"phase": phase, "entry": entry}))
        .collect();
    session.print(&answer, |_| {
        all.iter()
            .filter_map(|(phase, entry)| event_line(phase, &entry.event))
            .collect()
    });
    Ok(())
}

/// Waits until `run` is over or needs a person.
fn wait(session: &mut Session, run: &str, timeout: Option<Duration>) -> Result<u8, Failed> {
    let started = Instant::now();
    let code = loop {
        let state = session.get(run)?.summary.state;
        if is_final(&state) {
            break final_code(&state);
        }
        // A pause that ends by itself (the board's cache is being made) has no item, so the Queue says who is needed.
        let waits = !session.queue(None, Some(run.to_string()))?.items.is_empty();
        if waits && !matches!(state, RunState::Integrating {}) {
            break exit::WAITING;
        }
        if timeout.is_some_and(|limit| started.elapsed() >= limit) {
            break exit::TIMED_OUT;
        }
        std::thread::sleep(POLL);
    };
    let (got, items) = (
        session.get(run)?,
        session.queue(None, Some(run.to_string()))?.items,
    );
    session.print(&json!({"run": got.summary, "queue": items}), |_| {
        let waiting = if items.is_empty() {
            String::new()
        } else {
            queue_text(&items)
        };
        format!("{}{waiting}", run_line(&got.summary))
    });
    Ok(code)
}

/// The key of the one task `id` names: a key (`plan:ts-0012-ua`), a full id or a short form, as `collide task` takes them.
fn key_of(session: &mut Session, board: &str, id: &str) -> Result<String, Failed> {
    let started = Instant::now();
    let listed: TaskListResult = loop {
        let listed: TaskListResult = session.call("task.list", &json!({"board": board}))?;
        // Before the first listing is done the answer is what the last run cached, or less.
        if !listed.refreshing {
            break listed;
        }
        if started.elapsed() >= SETTLE {
            return Err((
                exit::FAILED,
                "the board's first listing did not finish; nothing was started".to_string(),
            ));
        }
        std::thread::sleep(POLL);
    };
    if id.contains(':') {
        return listed
            .tasks
            .iter()
            .find(|task| task.key == id)
            .map(|task| task.key.clone())
            .ok_or_else(|| no_task(id));
    }
    match resolve(&listed.tasks, id) {
        Lookup::One(task) => Ok(task.key.clone()),
        Lookup::Many(matches) => Err((
            exit::ID,
            format!("{}; nothing was started", ambiguous_message(id, &matches)),
        )),
        Lookup::None | Lookup::Malformed => Err(no_task(id)),
    }
}

fn no_task(id: &str) -> Failed {
    (
        exit::ID,
        format!("no task `{id}` on this board; nothing was started"),
    )
}

/// Starts a run for each of `tasks`. Every id is looked up before any run starts.
fn start(
    session: &mut Session,
    board: &str,
    tasks: &[String],
    options: &Value,
) -> Result<(), Failed> {
    let mut keys = Vec::new();
    for id in tasks {
        keys.push(key_of(session, board, id)?);
    }
    let mut runs = Vec::new();
    let mut refused = None;
    for key in keys {
        let mut params = options.clone();
        params["board"] = json!(board);
        params["tasks"] = json!([key]);
        match session.call("run.start", &params) {
            Ok(RunStartResult::Started { run }) => runs.push(json!({"task": key, "run": run})),
            Ok(RunStartResult::Refused { problems }) => {
                let why: Vec<String> = problems
                    .into_iter()
                    .map(|problem| problem.message)
                    .collect();
                refused = Some((
                    exit::REFUSED,
                    format!("{key} was not started: {}", why.join("; ")),
                ));
                break;
            }
            Err(error) => {
                refused = Some(error);
                break;
            }
        }
    }
    session.print(&runs, |runs| {
        let word = |value: &Value| value.as_str().unwrap_or_default().to_string();
        runs.iter()
            .map(|run| format!("{}  {}\n", word(&run["run"]), word(&run["task"])))
            .collect()
    });
    refused.map_or(Ok(()), Err)
}

fn answer(session: &mut Session, board: Option<String>, asked: Asked) -> Result<u8, Failed> {
    match asked {
        Asked::List(scope) => {
            let params = RunListParams {
                board,
                scope,
                task: None,
                limit: None,
                cursor: None,
            };
            let listed: RunListResult = session.call("run.list", &params)?;
            session.print(&listed, |listed| listed.runs.iter().map(run_line).collect());
        }
        Asked::Show(run) => {
            let got = session.get(&run)?;
            session.print(&got, run_text);
        }
        Asked::Output(run) => output(session, &run)?,
        Asked::Diff(run, path) => {
            let diff: RunDiffResult = session.call("run.diff", &RunDiffParams { run, path })?;
            session.print(&diff, diff_text);
        }
        Asked::Wait(run, timeout) => return wait(session, &run, timeout),
        Asked::Start(tasks, options) => {
            let board = board.ok_or((
                exit::FAILED,
                "this folder is not in a git checkout, and a board is a checkout".to_string(),
            ))?;
            start(session, &board, &tasks, &options)?;
        }
        Asked::Accept(run) => {
            let asked: RunAskAcceptResult =
                session.call("run.ask_accept", &RunAskAcceptParams { run })?;
            session.print(&asked, |_| {
                "Nothing is merged yet: a confirmation waits for the person in Collide.\n"
                    .to_string()
            });
            return Ok(exit::CONFIRMATION);
        }
        Asked::Queue(run) => {
            let board = board.filter(|_| run.is_none());
            let listed = session.queue(board, run)?;
            session.print(&listed, |listed| queue_text(&listed.items));
        }
        Asked::SessionQueueAdd { task, text } => {
            let result: SessionQueueEntryResult =
                session.call("session_queue.add", &SessionQueueAddParams { task, text })?;
            session.print(&result, |result| session_queue_entry_line(&result.entry));
        }
        Asked::SessionQueueNext => {
            let result: SessionQueueNextResult =
                session.call("session_queue.next", &SessionQueueNextParams {})?;
            session.print(&result, |result| match &result.entry {
                Some(entry) => session_queue_entry_line(entry),
                None => "session queue is empty\n".to_string(),
            });
        }
        Asked::SessionQueueDone(id) => {
            let result: SessionQueueEntryResult =
                session.call("session_queue.done", &SessionQueueDoneParams { id })?;
            session.print(&result, |result| session_queue_entry_line(&result.entry));
        }
        Asked::SessionQueueList => {
            let result: SessionQueueListResult =
                session.call("session_queue.list", &SessionQueueListParams {})?;
            session.print(&result, session_queue_list_text);
        }
    }
    Ok(exit::OK)
}

/// Runs `collide <word>` against the daemon at `paths`, from the folder `cwd`. Outside a checkout the lists are of
/// every board.
pub fn run_with(
    paths: &DaemonPaths,
    word: &str,
    args: &[String],
    cwd: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let (asked, as_json) = match parse(word, args) {
        Ok(parsed) => parsed,
        Err(message) => {
            let _ = writeln!(err, "collide {word}: {message}\n{USAGE}");
            return exit::USAGE;
        }
    };
    if let Err(message) = ensure_running_from_cli(paths) {
        let _ = writeln!(
            err,
            "collide {word}: the daemon is not running and did not start: {message}"
        );
        return exit::FAILED;
    }
    let mut ask = || -> Result<u8, Failed> {
        let mut client = OwnerClient::connect(paths, &format!("collide {word}")).map_err(failed)?;
        let board = match asked {
            Asked::List(_) | Asked::Start(..) | Asked::Queue(None) => {
                open_board(&mut client, cwd).map_err(failed)?
            }
            _ => None,
        };
        answer(
            &mut Session {
                client,
                out,
                as_json,
            },
            board,
            asked.clone(),
        )
    };
    match ask() {
        Ok(code) => code,
        Err((code, message)) => {
            let _ = writeln!(err, "collide {word}: {message}");
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(word: &str, words: &[&str]) -> Result<(Asked, bool), String> {
        parse(
            word,
            &words.iter().map(|w| w.to_string()).collect::<Vec<_>>(),
        )
    }

    #[test]
    fn the_forms_are_read() {
        let run = || "r".to_string();
        assert_eq!(read("runs", &[]), Ok((Asked::List(RunScope::All), false)));
        assert_eq!(
            read("runs", &["--live", "--json"]),
            Ok((Asked::List(RunScope::Live), true))
        );
        assert_eq!(read("runs", &["r"]), Ok((Asked::Show(run()), false)));
        assert_eq!(
            read("runs", &["r", "diff", "a.rs"]),
            Ok((Asked::Diff(run(), Some("a.rs".into())), false))
        );
        assert_eq!(
            read("runs", &["r", "wait", "--timeout", "5"]),
            Ok((Asked::Wait(run(), Some(Duration::from_secs(5))), false))
        );
        assert_eq!(
            read("start", &["1", "2", "--budget", "2.5", "--away"]),
            Ok((
                Asked::Start(
                    vec!["1".into(), "2".into()],
                    json!({"budget_usd": 2.5, "presence": "absent"})
                ),
                false
            ))
        );
        assert_eq!(
            read("start", &["1", "--profile", "small-fix"]),
            Ok((
                Asked::Start(vec!["1".into()], json!({"profile": "small-fix"})),
                false
            ))
        );
    }

    #[test]
    fn a_wrong_line_is_refused() {
        for (word, words) in [
            ("runs", &["--live", "--finished"][..]),
            ("runs", &["r", "--live"]),
            ("runs", &["r", "jump"]),
            ("runs", &["r", "output", "--timeout", "5"]),
            ("runs", &["r", "wait", "--timeout"]),
            ("runs", &["r", "wait", "--timeout", "soon"]),
            ("start", &[]),
            ("start", &["1", "--budget", "lots"]),
            ("start", &["1", "--force"]),
            ("queue", &["a", "b"]),
            ("accept", &[]),
            ("accept", &["a", "b"]),
        ] {
            assert!(read(word, words).is_err(), "{word} {words:?}");
        }
    }

    #[test]
    fn the_session_queue_forms_are_read_and_cannot_name_a_session() {
        assert_eq!(
            read("queue", &["add", "--task", "plan:ts-1", "do", "it"]),
            Ok((
                Asked::SessionQueueAdd {
                    task: Some("plan:ts-1".into()),
                    text: "do it".into(),
                },
                false
            ))
        );
        assert_eq!(
            read("queue", &["add", "just text", "--json"]),
            Ok((
                Asked::SessionQueueAdd {
                    task: None,
                    text: "just text".into(),
                },
                true
            ))
        );
        assert_eq!(read("queue", &["next"]), Ok((Asked::SessionQueueNext, false)));
        assert_eq!(
            read("queue", &["done"]),
            Ok((Asked::SessionQueueDone(None), false))
        );
        assert_eq!(
            read("queue", &["done", "sq-4", "--json"]),
            Ok((Asked::SessionQueueDone(Some("sq-4".into())), true))
        );
        assert_eq!(
            read("queue", &["list", "--json"]),
            Ok((Asked::SessionQueueList, true))
        );
        for bad in [
            &["add"][..],
            &["add", "--task"][..],
            &["add", "--session", "desk-1", "hi"][..],
            &["next", "--session", "desk-1"][..],
            &["next", "desk-1"][..],
            &["done", "--session", "desk-1"][..],
            &["done", "sq-1", "sq-2"][..],
            &["list", "--session", "desk-1"][..],
            &["list", "desk-1"][..],
        ] {
            assert!(read("queue", bad).is_err(), "queue {bad:?}");
        }
    }

    #[test]
    fn what_an_agent_wrote_cannot_reach_the_terminal_as_a_control_code() {
        assert_eq!(one_line("a\u{1b}[2Jb\nc"), "a [2Jb c");
    }
}
