//! The fake ACP child, started for a test (`fixtures/fake_acp.py`; its step format is in that file's docstring).
//!
//! Two ways to run it, both with an environment of the test's own (`env_clear()`, then `HOME` and `COLLIDE_DAEMON_ROOT`
//! in a temp root) and no daemon:
//!
//! - [`FakeAcp`] is a plain child of the test with its stdin and stdout piped, and no shim or session: the test is the
//!   client;
//! - [`play`] runs it under the real shim ([`collide_host::shim::Shim`]) with a live [`AcpSession`] fed from the shim's
//!   line hook, as the daemon will, so the journal the shim wrote is the one a replay is checked against.
//!
//! Both reap what they start, so a test that fails first still leaves no child behind.

use super::common::{PYTHON, TempRoot};
use collide_core::adapter::{AgentSession, ExitInfo, StampedEvent, Step};
use collide_core::agent::AgentEvent;
use collide_host::adapters::acp::options::AcpOptions;
use collide_host::adapters::acp::session::AcpSession;
use collide_host::shim::{self, ChildStdio, Limits, Shim, ShimSpec, Sinks, files};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// How long a test waits for a line from the child before it calls the recording stuck.
const PATIENCE: Duration = Duration::from_secs(20);

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/adapters/acp/fixtures")
}

pub fn fake_acp_script() -> PathBuf {
    fixtures().join("fake_acp.py")
}

/// The folder of the recordings.
pub fn recordings_dir() -> PathBuf {
    fixtures().join("recordings")
}

/// The recording `name`, a file of `fixtures/recordings/`.
pub fn recording(name: &str) -> PathBuf {
    recordings_dir().join(format!("{name}.jsonl"))
}

/// The steps of a recording, in order: a blank line and a comment are not steps.
pub fn steps(recording: &Path) -> Vec<Value> {
    let text =
        fs::read_to_string(recording).unwrap_or_else(|e| panic!("{}: {e}", recording.display()));
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| serde_json::from_str(l).expect("a step is JSON"))
        .collect()
}

/// What a recording says the child writes to stdout, in order: the `say` steps as the JSON they hold (with any
/// `{"$id": name}` still in it) and the `say_text` steps as strings.
pub fn said(recording: &Path) -> Vec<Value> {
    steps(recording)
        .into_iter()
        .filter_map(|step| step.get("say").or_else(|| step.get("say_text")).cloned())
        .collect()
}

/// A line the child wrote, as the value it says: the JSON it holds, or the text when it is not JSON.
pub fn value_of_line(line: &[u8]) -> Value {
    let text = String::from_utf8(line.to_vec()).expect("a line of text");
    let text = text.strip_suffix('\n').expect("a line ends with a newline");
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()))
}

/// What the child left when it ended.
#[derive(Debug)]
pub struct Ended {
    pub code: Option<i32>,
    pub stderr: String,
}

/// The fake ACP child as a plain child of the test.
pub struct FakeAcp {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    lines: Receiver<Vec<u8>>,
    stderr: Option<JoinHandle<String>>,
}

impl FakeAcp {
    /// Starts the child on the recording file `path`, with `root` as its home, its daemon root and its working
    /// folder.
    pub fn start(root: &TempRoot, path: &Path) -> FakeAcp {
        let mut child = Command::new(PYTHON)
            .arg(fake_acp_script())
            .arg(path)
            .current_dir(root.path())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root.path())
            .env("COLLIDE_DAEMON_ROOT", root.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("python3 starts the fake ACP child");
        let stdin = child.stdin.take();
        let mut stdout = BufReader::new(child.stdout.take().expect("piped"));
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            loop {
                let mut line = Vec::new();
                match stdout.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {
                        if send.send(line).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        let mut stderr = child.stderr.take().expect("piped");
        let stderr = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = std::io::Read::read_to_string(&mut stderr, &mut text);
            text
        });
        FakeAcp {
            child: Some(child),
            stdin,
            lines,
            stderr: Some(stderr),
        }
    }

    /// The next line the child wrote to stdout, with its newline; `None` once stdout has closed.
    pub fn next_line(&mut self) -> Option<Vec<u8>> {
        match self.lines.recv_timeout(PATIENCE) {
            Ok(line) => Some(line),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                panic!("the fake ACP child wrote nothing for {PATIENCE:?}")
            }
        }
    }

    /// The next line, as the value it says.
    pub fn next_value(&mut self) -> Option<Value> {
        self.next_line().map(|line| value_of_line(&line))
    }

    /// Whether the child writes nothing for `within`. A line that arrives in that time is taken, and is a `false`.
    pub fn quiet_for(&mut self, within: Duration) -> bool {
        matches!(
            self.lines.recv_timeout(within),
            Err(RecvTimeoutError::Timeout)
        )
    }

    /// Writes `bytes` to the child's stdin.
    pub fn send_bytes(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        stdin.write_all(bytes).expect("the child reads stdin");
        stdin.flush().expect("the child reads stdin");
    }

    /// Writes `message` as one line of JSON.
    pub fn send(&mut self, message: &Value) {
        let mut bytes = serde_json::to_vec(message).expect("a message is JSON");
        bytes.push(b'\n');
        self.send_bytes(&bytes);
    }

    pub fn close_stdin(&mut self) {
        self.stdin = None;
    }

    /// Whether the child is still running.
    pub fn is_running(&mut self) -> bool {
        let child = self.child.as_mut().expect("not finished");
        child.try_wait().expect("the child can be asked").is_none()
    }

    /// Closes stdin, waits for the child to end and reads its exit code and stderr.
    pub fn finish(mut self) -> Ended {
        self.close_stdin();
        let status = self.child.take().expect("not finished").wait().unwrap();
        Ended {
            code: status.code(),
            stderr: self.stderr.take().unwrap().join().unwrap(),
        }
    }
}

impl Drop for FakeAcp {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

// ---- a live session under the real shim ---------------------------------------------------------------------------

/// The shim and its child, killed and reaped if the test ends before [`play`] finishes it.
struct Running(Option<Shim>);

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(shim) = self.0.take() {
            let pid = shim.identity().pid;
            // SAFETY: `kill` takes two integers; the pid is the child this test's shim started and has not reaped.
            unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) };
            let _ = shim::reap(pid);
        }
    }
}

/// A live session and everything it made, behind the lock the shim's line hook and the driver share.
struct Live {
    session: AcpSession,
    events: Vec<StampedEvent>,
}

/// What [`play`] leaves: the live session as it ended, all of its events in order (a fed event has the stored time
/// of its line; one made by `start`, `send_turn` or `answer` has none), the bytes of the journal the real shim
/// wrote, and the exit information `finish` takes.
pub struct Played {
    pub session: AcpSession,
    pub events: Vec<StampedEvent>,
    pub journal: Vec<u8>,
    pub exit: ExitInfo,
}

impl Played {
    /// The events a replay makes: those that came from a line of the child's.
    pub fn fed_events(&self) -> Vec<StampedEvent> {
        self.events
            .iter()
            .filter(|stamped| stamped.wall_ns.is_some())
            .cloned()
            .collect()
    }

    /// The agent events only, in order.
    pub fn agent_events(&self) -> Vec<AgentEvent> {
        self.events.iter().map(|s| s.event.clone()).collect()
    }
}

/// Whether the session says no prompt will follow: the agent cannot be given the model the request names, or it takes
/// no HTTP MCP server and the options need one (ts-0208-dx).
fn is_refused_model(event: &AgentEvent) -> bool {
    matches!(event, AgentEvent::Other { raw_type, .. }
        if matches!(raw_type.as_str(), "model_unavailable" | "mcp_http_no" | "mcp_http_unknown"))
}

/// Runs the child on `recording` under the real shim, with a live session built from `options`. The session writes
/// `initialize` in `start`, and each line the child writes goes through its `feed`; what `feed` writes is written to
/// the child (and so journaled) after the line, as the daemon will do. The first prompt is the options' own. `turns`
/// are the turns after it: the next one is sent each time a turn ends. `react` is called with each event the child's
/// lines make, to answer a request or cancel (what it returns is written to the child). Stdin closes after the last
/// turn ends, or when the session says the model is unavailable. A recording must end every turn it has with a
/// response, or the run waits for one.
pub fn play(
    recording: &Path,
    options: AcpOptions,
    turns: &[&str],
    react: impl FnMut(&mut AcpSession, &AgentEvent) -> Step,
) -> Played {
    run(recording, options, turns, None, &mut |_| {}, react)
}

/// [`play`] with `prepare` called first with the child's working folder, which is empty until then: a test makes the
/// files and links a recording's `{"$cwd": path}` names there (ts-0208-dx).
pub fn play_with(
    recording: &Path,
    options: AcpOptions,
    turns: &[&str],
    mut prepare: impl FnMut(&Path),
    react: impl FnMut(&mut AcpSession, &AgentEvent) -> Step,
) -> Played {
    run(recording, options, turns, None, &mut prepare, react)
}

/// Like [`play`], for a child that goes away before its turn ends. The session reads `lines` lines of the child's and
/// writes what it writes; stdin is then closed and the child is waited for. Its exit and the journal are what is left.
pub fn play_until_exit(
    recording: &Path,
    options: AcpOptions,
    lines: usize,
    react: impl FnMut(&mut AcpSession, &AgentEvent) -> Step,
) -> Played {
    run(recording, options, &[], Some(lines), &mut |_| {}, react)
}

fn run(
    recording: &Path,
    options: AcpOptions,
    turns: &[&str],
    lines: Option<usize>,
    prepare: &mut dyn FnMut(&Path),
    mut react: impl FnMut(&mut AcpSession, &AgentEvent) -> Step,
) -> Played {
    let root = TempRoot::new();
    let run_dir = root.join("run");
    fs::create_dir(&run_dir).unwrap();
    prepare(root.path());
    let spec = ShimSpec {
        program: PYTHON.into(),
        args: vec![
            fake_acp_script().display().to_string(),
            recording.display().to_string(),
        ],
        env: BTreeMap::from([
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("HOME".to_string(), root.path().display().to_string()),
            (
                "COLLIDE_DAEMON_ROOT".to_string(),
                root.path().display().to_string(),
            ),
        ]),
        cwd: root.path().to_path_buf(),
        run_dir: run_dir.clone(),
        stdio: ChildStdio::Pipes,
        daemon: None,
        containment: None,
    };

    let live = Arc::new(Mutex::new(Live {
        session: AcpSession::new(options),
        events: Vec::new(),
    }));
    let (fed, steps) = mpsc::channel::<Step>();
    let hook_live = Arc::clone(&live);
    let mut sinks = Sinks::files(&run_dir).unwrap();
    sinks.on_line = Some(Box::new(move |line, wall_ns| {
        let step = {
            let mut live = hook_live.lock().unwrap();
            let step = live.session.feed(line, wall_ns);
            live.events.extend(step.events.clone());
            step
        };
        let _ = fed.send(step);
    }));
    let limits = Limits {
        drain_after_exit: Duration::from_secs(5),
        ..Limits::default()
    };
    let running = Running(Some(
        Shim::start_with(&spec, limits, sinks).expect("the shim starts"),
    ));
    let shim = || running.0.as_ref().expect("not finished");

    // One call of the live session: its events are kept, and what it writes goes to the child (and so to the journal).
    // The lock is held for the call and not for the write, so the shim's line hook is never kept waiting.
    let drive = |call: &mut dyn FnMut(&mut AcpSession) -> Step| {
        let step = {
            let mut live = live.lock().unwrap();
            let step = call(&mut live.session);
            live.events.extend(step.events.clone());
            step
        };
        for bytes in &step.writes {
            shim().write_to_child(bytes).expect("the child reads stdin");
        }
    };
    let mut turns = turns.iter();
    drive(&mut |session| session.start());
    let mut read = 0;
    'run: loop {
        if lines == Some(read) {
            break;
        }
        let step = steps.recv_timeout(PATIENCE).expect("a line from the child");
        read += 1;
        for bytes in &step.writes {
            shim().write_to_child(bytes).expect("the child reads stdin");
        }
        for stamped in step.events {
            drive(&mut |session| react(session, &stamped.event));
            if is_refused_model(&stamped.event) {
                // The phase cannot go on and no turn will end: the host stops the child, as it stops a failed phase.
                break 'run;
            }
            if matches!(stamped.event, AgentEvent::TurnEnd { .. }) {
                match turns.next() {
                    Some(text) => drive(&mut |session| session.send_turn(text)),
                    None => break 'run,
                }
            }
        }
    }
    shim().close_stdin().unwrap();
    let outcome = shim().finish().expect("the child is reaped");
    let exit = ExitInfo {
        record: Some(outcome.keeper.record().clone()),
        stderr_tail: fs::read_to_string(run_dir.join(files::STDERR_LOG)).unwrap_or_default(),
    };
    let journal = fs::read(run_dir.join(files::JOURNAL)).unwrap();
    drop(running);
    let Live { session, events } = Arc::try_unwrap(live)
        .ok()
        .expect("the shim is done with the hook")
        .into_inner()
        .unwrap();
    Played {
        session,
        events,
        journal,
        exit,
    }
}
