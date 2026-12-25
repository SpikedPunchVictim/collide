//! The base environment (0.2, The base environment; measured S4). An app started from Finder or launchd gets a
//! minimal `PATH` and no `LANG`, so the daemon captures the login shell's environment, and everything Collide starts
//! gets that environment minus a list of variables.
//!
//! - **The capture** runs `$SHELL -l -i -c` and has it print `env -0` between nonce markers, with stdin from
//!   `/dev/null`, in a session of its own that is killed after reading, under [`CAPTURE_TIMEOUT`], with output capped
//!   at [`CAPTURE_CAP_BYTES`]. On failure the daemon falls back to the minimal environment and logs the shell and the
//!   reason ([`EnvSource::Minimal`]). `LANG` is set when missing ([`FALLBACK_LANG`]).
//! - **A capture in flight is ended when the daemon stops** (ts-0165-ab). The capture's session is not the daemon's, so
//!   nothing else would end it: [`CaptureSessions`] holds the live ones and kills them.
//! - **It is captured again when the app starts** (R5), and each new phase uses the newest capture. A phase already
//!   running keeps the environment it started with, which is why [`BaseEnvironment`] is a value a phase copies and not
//!   a view of the daemon's current one.
//! - **What a child does not get** is the adapter's [`EnvStrip`] (0.3) and [`ALWAYS_STRIPPED`], for
//!   [`BaseEnvironment::for_child`]: the daemon's own work and the git fetch use it, because they need the person's
//!   credentials.
//! - **What an agent's child does not get** is that and every secret-shaped name too
//!   ([`BaseEnvironment::for_scrubbed_child`], ts-0247-vb): the scrub, with git's sign-in turned off. It returns the
//!   names it removed, which a run's record keeps. The commands of gates and workspace hooks will use the same form
//!   (Stage 7, [`crate::hooks`]).
//!
//! | tag | function | what it does |
//! |---|---|---|
//! | `daemon: base environment` | [`BaseEnvironment::capture`], [`BaseEnvironment::for_child`] | the capture, and the environment of one child |
//! | `daemon: base environment` | [`BaseEnvironment::for_scrubbed_child`] | an agent's child's scrubbed environment |

use crate::clock::{Clock, Clocks, Reading, Timer};
use crate::os::process;
use crate::stop::RUNTIME_MARKER;
use collide_core::adapter::EnvStrip;
use collide_core::env_scrub::is_secret_shaped;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

/// The most output the capture reads, in bytes (0.2: 1 MiB).
pub const CAPTURE_CAP_BYTES: usize = 1024 * 1024;

/// How long the capture may take before its session is killed. The plan says "under a timeout" and gives no number;
/// a login shell that loads a heavy profile takes seconds.
pub const CAPTURE_TIMEOUT: Duration = Duration::from_secs(10);

/// The variables removed from every child whatever the adapter says (0.2): terminal session ids, which name a
/// terminal the child is not in, launchd's service markers, and the runtime mark. The daemon carries the mark, so its
/// login shell hands it to the capture; a child that kept it would be taken for a runtime process, and a stop would
/// never signal it. Only a shim carries the mark, set on its own command.
pub const ALWAYS_STRIPPED: [&str; 5] = [
    "TERM_SESSION_ID",
    "ITERM_SESSION_ID",
    "XPC_SERVICE_NAME",
    "XPC_FLAGS",
    RUNTIME_MARKER,
];

/// The `LANG` set when the captured environment has none. The plan does not name a value.
pub const FALLBACK_LANG: &str = "en_US.UTF-8";

/// Where an environment came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvSource {
    /// The login shell `shell` printed it.
    LoginShell { shell: String },
    /// Windows gave it: there is no login shell there, and a person's variables are the system's to hand out
    /// ([`crate::os::system::user_environment`]).
    #[cfg(windows)]
    System,
    /// The capture failed, so this is the minimal environment. `shell` is the shell that was tried, when there was
    /// one, and `reason` is why it failed, for the log.
    Minimal {
        shell: Option<String>,
        reason: String,
    },
}

/// What a capture is run with. The defaults are the plan's; a test gives a short timeout, a small cap and its own
/// fallback so that it never waits and never depends on the environment of the process that runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureOptions {
    /// How long the shell may take, on the uptime clock (a work timeout, 0.2 Clocks).
    pub timeout: Duration,
    /// The most output read, in bytes.
    pub cap_bytes: usize,
    /// The minimal environment a failed capture falls back to. It is the daemon's own: what launchd gave it
    /// (`USER`, `HOME`, `PATH` from the job's plist).
    pub fallback: BTreeMap<String, String>,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        CaptureOptions {
            timeout: CAPTURE_TIMEOUT,
            cap_bytes: CAPTURE_CAP_BYTES,
            fallback: std::env::vars_os()
                .filter_map(|(k, v)| {
                    let name = k.into_string().ok()?;
                    // Windows spells it `Path` and takes any case; the crate looks it up as `PATH`.
                    let name = if cfg!(windows) && name.eq_ignore_ascii_case("PATH") {
                        "PATH".to_string()
                    } else {
                        name
                    };
                    Some((name, v.into_string().ok()?))
                })
                .collect(),
        }
    }
}

/// One capture of the base environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseEnvironment {
    pub vars: BTreeMap<String, String>,
    pub source: EnvSource,
    /// The wall-clock reading when the capture finished, so the newest of two can be told.
    pub captured_at: Reading,
}

impl BaseEnvironment {
    /// Captures the environment of `shell`'s login session. It does not fail: a capture that fails returns
    /// [`EnvSource::Minimal`] with the reason.
    pub fn capture(shell: &str, clocks: &dyn Clocks) -> BaseEnvironment {
        BaseEnvironment::capture_with(shell, clocks, &CaptureOptions::default())
    }

    /// [`BaseEnvironment::capture`] with the timeout, the cap and the fallback given.
    pub fn capture_with(
        shell: &str,
        clocks: &dyn Clocks,
        options: &CaptureOptions,
    ) -> BaseEnvironment {
        BaseEnvironment::capture_in(shell, clocks, options, &CaptureSessions::default())
    }

    /// [`BaseEnvironment::capture_with`] with the capture's session kept in `sessions`, so that
    /// [`CaptureSessions::end_all`] ends it while it runs.
    pub fn capture_in(
        shell: &str,
        clocks: &dyn Clocks,
        options: &CaptureOptions,
        sessions: &CaptureSessions,
    ) -> BaseEnvironment {
        #[cfg(windows)]
        if shell.is_empty() {
            return BaseEnvironment {
                vars: with_lang(crate::os::system::user_environment(&options.fallback)),
                source: EnvSource::System,
                captured_at: clocks.read(Clock::Wall),
            };
        }
        let (vars, source) = match run_login_shell(shell, clocks, options, sessions) {
            Ok(vars) => (
                vars,
                EnvSource::LoginShell {
                    shell: shell.to_string(),
                },
            ),
            Err(reason) => (
                options.fallback.clone(),
                EnvSource::Minimal {
                    shell: Some(shell.to_string()),
                    reason,
                },
            ),
        };
        BaseEnvironment {
            vars: with_lang(vars),
            source,
            captured_at: clocks.read(Clock::Wall),
        }
    }

    /// The environment of one child: this capture, minus `strip` and [`ALWAYS_STRIPPED`], plus `extra` (the adapter's
    /// own variables, and the run's `COLLIDE_RUN` and `COLLIDE_RUN_START`), never with the runtime mark.
    pub fn for_child(
        &self,
        strip: &EnvStrip,
        extra: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        let mut env: BTreeMap<String, String> = self
            .vars
            .iter()
            .filter(|(name, _)| {
                let name = name.as_str();
                !ALWAYS_STRIPPED.contains(&name)
                    && !strip.names.iter().any(|n| n == name)
                    && !strip.prefixes.iter().any(|p| name.starts_with(p.as_str()))
            })
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        env.extend(extra.iter().map(|(k, v)| (k.clone(), v.clone())));
        // A layer over the base (a role's `env`) never gives the mark back: a child with it would never be stopped.
        env.remove(RUNTIME_MARKER);
        env
    }

    /// The environment of a child that must not hold the person's secrets (ts-0247-vb; 0.2, The scrub): a run's agent,
    /// and the commands of gates and workspace hooks when Stage 7 runs them.
    ///
    /// The steps, in order:
    /// 1. what [`BaseEnvironment::for_child`] takes out (the adapter's `strip` and [`ALWAYS_STRIPPED`]);
    /// 2. every name that [`is_secret_shaped`] is removed, unless the adapter's `keep_names` and `keep_prefixes` or the
    ///    person's `keep` list (names, whole and in their case) say to keep it;
    /// 3. `extra` is added, so an agent entry's `secrets`, a role's `env` and the adapter's variables arrive whatever
    ///    their names;
    /// 4. the runtime mark is taken out and git's sign-in is turned off ([`GIT_SIGN_IN_OFF`]), last, so no layer gives
    ///    either back. A layer that sets git config entries of its own (a read-only reviewer's git hygiene,
    ///    ts-0336-rv) keeps them: the sign-in entry is appended after them ([`turn_git_sign_in_off`]).
    ///
    /// `removed` is the names step 2 took out of the base, sorted, and never a value. It does not hold a name step 1
    /// removed, and a name in `extra` that is in it was removed from the base and given back by the layer.
    pub fn for_scrubbed_child(
        &self,
        strip: &EnvStrip,
        keep: &[String],
        extra: &BTreeMap<String, String>,
    ) -> ScrubbedEnv {
        let mut env = self.for_child(strip, &BTreeMap::new());
        let kept = |name: &str| {
            strip.keep_names.iter().any(|n| n == name)
                || strip
                    .keep_prefixes
                    .iter()
                    .any(|p| name.starts_with(p.as_str()))
                || keep.iter().any(|n| n == name)
        };
        let removed: Vec<String> = env
            .keys()
            .filter(|name| is_secret_shaped(name) && !kept(name))
            .cloned()
            .collect();
        for name in &removed {
            env.remove(name);
        }
        env.extend(extra.iter().map(|(k, v)| (k.clone(), v.clone())));
        env.remove(RUNTIME_MARKER);
        turn_git_sign_in_off(&mut env, extra);
        // A `BTreeMap` is in byte order, so `removed` already is, and a lower-case name sorts after an upper-case one.
        ScrubbedEnv { env, removed }
    }
}

fn with_lang(mut vars: BTreeMap<String, String>) -> BTreeMap<String, String> {
    if vars.get("LANG").is_none_or(|lang| lang.is_empty()) {
        vars.insert("LANG".to_string(), FALLBACK_LANG.to_string());
    }
    vars
}

/// What a scrubbed child gets, and the names the scrub took out ([`BaseEnvironment::for_scrubbed_child`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrubbedEnv {
    pub env: BTreeMap<String, String>,
    pub removed: Vec<String>,
}

/// Git's own sign-in, turned off for a scrubbed child (0.2; open question 33): `GIT_CONFIG_COUNT=1` with the one key
/// `credential.helper` set to the empty text, which git reads as "forget every helper before this one". Environment
/// config comes after the files, so it overrides the person's global and system helpers (the osxkeychain helper is
/// usually in the system file). Measured with real git in `tests/git_sign_in.rs`.
pub const GIT_SIGN_IN_OFF: [(&str, &str); 3] = [
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "credential.helper"),
    ("GIT_CONFIG_VALUE_0", ""),
];

/// The most git config entries a layer may set through `GIT_CONFIG_COUNT` before [`turn_git_sign_in_off`] stops
/// trusting the count and writes [`GIT_SIGN_IN_OFF`] over it.
const LAYERED_GIT_CONFIG_MAX: usize = 256;

/// Turns git's sign-in off in `env`, last (step 4 of [`BaseEnvironment::for_scrubbed_child`]).
///
/// When `extra` (the layers over the base) sets `GIT_CONFIG_COUNT=n` with every `GIT_CONFIG_KEY_i` and
/// `GIT_CONFIG_VALUE_i` for `i < n`, those entries stay and `credential.helper` is entry `n`: git reads environment
/// entries in order and the last one wins, so the sign-in is still off and the layer's own entries still apply (the
/// read-only reviewer's git hygiene, ts-0336-rv). Otherwise, a count from the base or a count that does not add up,
/// [`GIT_SIGN_IN_OFF`] is written as before.
pub fn turn_git_sign_in_off(env: &mut BTreeMap<String, String>, extra: &BTreeMap<String, String>) {
    let layered = extra
        .get("GIT_CONFIG_COUNT")
        .and_then(|count| count.parse::<usize>().ok())
        .filter(|&count| {
            count < LAYERED_GIT_CONFIG_MAX
                && (0..count).all(|i| {
                    extra.contains_key(&format!("GIT_CONFIG_KEY_{i}"))
                        && extra.contains_key(&format!("GIT_CONFIG_VALUE_{i}"))
                })
        });
    match layered {
        Some(count) => {
            env.insert(
                format!("GIT_CONFIG_KEY_{count}"),
                "credential.helper".to_string(),
            );
            env.insert(format!("GIT_CONFIG_VALUE_{count}"), String::new());
            env.insert("GIT_CONFIG_COUNT".to_string(), (count + 1).to_string());
        }
        None => env.extend(
            GIT_SIGN_IN_OFF
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string())),
        ),
    }
}

impl EnvSource {
    /// One line for the daemon's log: the shell, and the reason when the capture fell back.
    pub fn describe(&self) -> String {
        match self {
            #[cfg(windows)]
            EnvSource::System => "base environment taken from Windows".to_string(),
            EnvSource::LoginShell { shell } => format!("base environment captured from {shell}"),
            EnvSource::Minimal { shell, reason } => format!(
                "base environment fell back to the minimal one: shell {}: {reason}",
                shell.as_deref().unwrap_or("(none)")
            ),
        }
    }
}

/// The reason a capture gives when [`CaptureSessions::end_all`] ended it, or came before it could start.
const ENDED_REASON: &str = "the daemon is stopping, so the capture was ended";

/// The sessions of the captures that are running, so that a daemon that stops ends them (ts-0165-ab). A capture runs
/// in a session of its own, which the daemon's stop does not reach: one still in flight would outlive the daemon.
#[derive(Default)]
pub struct CaptureSessions {
    state: Mutex<SessionsState>,
}

#[derive(Default)]
struct SessionsState {
    /// The pid of each shell that has not been waited for. It is the id of the shell's process group.
    live: BTreeSet<u32>,
    /// Set by [`CaptureSessions::end_all`]; no capture starts after it.
    ended: bool,
}

impl CaptureSessions {
    /// Kills the session of every capture in flight, and refuses the captures that come after.
    pub fn end_all(&self) {
        let mut state = self.lock();
        state.ended = true;
        for pid in &state.live {
            process::kill_group(*pid);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SessionsState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn is_ended(&self) -> bool {
        self.lock().ended
    }

    /// Records a shell that was just started. False when the sessions have ended, and the shell is not recorded.
    fn add(&self, pid: u32) -> bool {
        let mut state = self.lock();
        if state.ended {
            return false;
        }
        state.live.insert(pid);
        true
    }

    /// Kills the session of a shell and forgets it. This is done before the shell is waited for, under the lock that
    /// [`CaptureSessions::end_all`] takes: a pid in `live` is therefore always one that nothing else can have taken.
    fn release(&self, pid: u32) {
        let mut state = self.lock();
        process::kill_group(pid);
        process::forget_group(pid);
        state.live.remove(&pid);
    }
}

/// How long the loop waits for output before it looks at the timer again.
const POLL_SLICE: Duration = Duration::from_millis(50);

/// The bytes read from the shell, and why reading stopped.
enum ReadEnd {
    /// The closing marker was seen.
    Marked,
    /// The shell closed its output.
    Closed,
    OverCap,
    TimedOut,
}

fn marker(kind: &str, nonce: &str) -> String {
    format!("COLLIDE-ENV-{kind}-{nonce}")
}

/// 64 bits from the system's random source, as hex, so a profile that prints something cannot print a marker.
fn nonce() -> String {
    let mut bytes = [0u8; 8];
    if crate::os::random_bytes(&mut bytes).is_err() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        bytes = (now ^ u64::from(std::process::id())).to_le_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Runs `shell -l -i -c` and returns the variables it printed between the markers.
fn run_login_shell(
    shell: &str,
    clocks: &dyn Clocks,
    options: &CaptureOptions,
    sessions: &CaptureSessions,
) -> Result<BTreeMap<String, String>, String> {
    if sessions.is_ended() {
        return Err(ENDED_REASON.to_string());
    }
    let nonce = nonce();
    let (begin, end) = (marker("BEGIN", &nonce), marker("END", &nonce));
    let script = format!("printf '%s' '{begin}'; env -0; printf '%s' '{end}'");
    let mut command = Command::new(shell);
    command
        .args(["-l", "-i", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // The shell becomes the leader of a session and of a process group of its own, whose id is its pid.
    let mut child = process::spawn_in_session(&mut command)
        .map_err(|e| format!("could not start {shell}: {e}"))?;
    // The sessions can have ended between the check above and the start.
    if !sessions.add(child.id()) {
        process::kill_group(child.id());
        process::forget_group(child.id());
        let _ = child.wait();
        return Err(ENDED_REASON.to_string());
    }
    let timer = Timer::start(Clock::Uptime, options.timeout, clocks.read(Clock::Uptime))
        .map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut buf = Vec::new();
    let outcome = read_output(stdout, &mut buf, &end, options.cap_bytes, || {
        timer.is_over(clocks.read(Clock::Uptime)).unwrap_or(true)
    });
    // The session is killed after reading, whatever was read, and before the shell is waited for: the shell's pid is
    // the group's id, and while it is unreaped nothing else can take it.
    sessions.release(child.id());
    let status = child.wait();
    // A capture that was cut short by the end of the sessions says so, not that the shell closed its output.
    if sessions.is_ended() && !matches!(outcome, Ok(ReadEnd::Marked)) {
        return Err(ENDED_REASON.to_string());
    }
    match outcome {
        Err(e) => Err(format!("could not read the output of {shell}: {e}")),
        Ok(ReadEnd::TimedOut) => Err(format!(
            "{shell} did not finish within {} s",
            options.timeout.as_secs_f64()
        )),
        Ok(ReadEnd::OverCap) => Err(format!(
            "{shell} printed more than the {}-byte cap",
            options.cap_bytes
        )),
        Ok(ReadEnd::Closed) => Err(format!(
            "{shell} printed no environment ({})",
            describe_status(status)
        )),
        Ok(ReadEnd::Marked) => parse_between(&buf, begin.as_bytes(), end.as_bytes())
            .ok_or_else(|| format!("{shell} printed its closing marker with no opening one")),
    }
}

fn describe_status(status: std::io::Result<std::process::ExitStatus>) -> String {
    match status {
        Ok(status) => match (status.code(), process::ending_signal(&status)) {
            (_, Some(signal)) => format!("ended by signal {signal}"),
            (Some(code), None) => format!("exit status {code}"),
            _ => "ended".to_string(),
        },
        Err(e) => format!("its status could not be read: {e}"),
    }
}

/// Reads `stdout` into `buf` until `end` is in it, the shell closes its output, the cap is passed or `over` says the
/// time is up. The reads are on a thread of their own, so that the timer is looked at while the shell prints nothing.
/// The thread ends with the shell's session, which the caller kills, or at its first piece that nobody takes.
fn read_output(
    mut stdout: std::process::ChildStdout,
    buf: &mut Vec<u8>,
    end: &str,
    cap: usize,
    over: impl Fn() -> bool,
) -> std::io::Result<ReadEnd> {
    let (send, pieces) = mpsc::sync_channel::<std::io::Result<Vec<u8>>>(4);
    std::thread::Builder::new()
        .name("collide-env-read".to_string())
        .spawn(move || {
            let mut chunk = [0u8; 8192];
            loop {
                let piece = match stdout.read(&mut chunk) {
                    Ok(0) => return,
                    Ok(n) => Ok(chunk[..n].to_vec()),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => Err(e),
                };
                let failed = piece.is_err();
                if send.send(piece).is_err() || failed {
                    return;
                }
            }
        })?;
    loop {
        if over() {
            return Ok(ReadEnd::TimedOut);
        }
        let before = buf.len();
        match pieces.recv_timeout(POLL_SLICE) {
            Ok(piece) => buf.extend_from_slice(&piece?),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(ReadEnd::Closed),
        }
        if buf.len() > cap {
            return Ok(ReadEnd::OverCap);
        }
        // A marker can straddle two reads, so the search starts a marker's length before the new bytes.
        let from = before.saturating_sub(end.len());
        if find(&buf[from..], end.as_bytes()).is_some() {
            return Ok(ReadEnd::Marked);
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// The variables between the markers: `NAME=value` entries ended by NULs.
fn parse_between(buf: &[u8], begin: &[u8], end: &[u8]) -> Option<BTreeMap<String, String>> {
    let start = find(buf, begin)? + begin.len();
    let stop = start + find(&buf[start..], end)?;
    let mut vars = BTreeMap::new();
    for entry in buf[start..stop].split(|b| *b == 0) {
        let text = String::from_utf8_lossy(entry);
        if let Some((name, value)) = text.split_once('=')
            && !name.is_empty()
        {
            vars.insert(name.to_string(), value.to_string());
        }
    }
    Some(vars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_capture_is_capped_at_one_mebibyte() {
        assert_eq!(CAPTURE_CAP_BYTES, 1_048_576);
    }

    #[test]
    fn terminal_session_ids_and_xpc_markers_are_always_stripped() {
        for name in [
            "TERM_SESSION_ID",
            "ITERM_SESSION_ID",
            "XPC_SERVICE_NAME",
            "XPC_FLAGS",
        ] {
            assert!(ALWAYS_STRIPPED.contains(&name), "{name}");
        }
    }

    #[test]
    fn the_runtime_marker_is_always_stripped() {
        assert!(ALWAYS_STRIPPED.contains(&"COLLIDE_RUNTIME"));
    }

    #[test]
    fn the_variables_between_the_markers_are_read_and_the_rest_is_ignored() {
        let text = b"banner\nB:A=1\0EMPTY=\0X=a=b\0noequals\0=novalue\0:Ebye";
        let vars = parse_between(text, b"B:", b":E").unwrap();
        assert_eq!(vars.get("A").map(String::as_str), Some("1"));
        assert_eq!(vars.get("EMPTY").map(String::as_str), Some(""));
        assert_eq!(vars.get("X").map(String::as_str), Some("a=b"));
        assert_eq!(vars.len(), 3);
    }

    #[test]
    fn a_closing_marker_with_no_opening_one_is_not_an_environment() {
        assert!(parse_between(b"A=1\0:E", b"B:", b":E").is_none());
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn with_no_layered_git_config_the_sign_in_triple_is_written() {
        // A count from the base is the person's, not a layer's: the triple is written over it.
        let mut env = map(&[
            ("GIT_CONFIG_COUNT", "3"),
            ("GIT_CONFIG_KEY_0", "core.pager"),
        ]);
        turn_git_sign_in_off(&mut env, &BTreeMap::new());
        assert_eq!(env.get("GIT_CONFIG_COUNT").map(String::as_str), Some("1"));
        assert_eq!(
            env.get("GIT_CONFIG_KEY_0").map(String::as_str),
            Some("credential.helper")
        );
        assert_eq!(env.get("GIT_CONFIG_VALUE_0").map(String::as_str), Some(""));
    }

    #[test]
    fn a_layers_git_config_entries_stay_and_the_sign_in_entry_comes_last() {
        let extra = map(&[
            ("GIT_CONFIG_COUNT", "2"),
            ("GIT_CONFIG_KEY_0", "core.hooksPath"),
            ("GIT_CONFIG_VALUE_0", "/dev/null"),
            ("GIT_CONFIG_KEY_1", "core.fsmonitor"),
            ("GIT_CONFIG_VALUE_1", "false"),
        ]);
        let mut env = extra.clone();
        turn_git_sign_in_off(&mut env, &extra);
        assert_eq!(env.get("GIT_CONFIG_COUNT").map(String::as_str), Some("3"));
        assert_eq!(
            env.get("GIT_CONFIG_KEY_0").map(String::as_str),
            Some("core.hooksPath")
        );
        assert_eq!(
            env.get("GIT_CONFIG_KEY_2").map(String::as_str),
            Some("credential.helper")
        );
        assert_eq!(env.get("GIT_CONFIG_VALUE_2").map(String::as_str), Some(""));
    }

    #[test]
    fn a_layered_count_that_does_not_add_up_falls_back_to_the_triple() {
        for extra in [
            map(&[
                ("GIT_CONFIG_COUNT", "2"),
                ("GIT_CONFIG_KEY_0", "a.b"),
                ("GIT_CONFIG_VALUE_0", ""),
            ]),
            map(&[("GIT_CONFIG_COUNT", "many")]),
            map(&[("GIT_CONFIG_COUNT", "100000")]),
        ] {
            let mut env = extra.clone();
            turn_git_sign_in_off(&mut env, &extra);
            assert_eq!(
                env.get("GIT_CONFIG_COUNT").map(String::as_str),
                Some("1"),
                "{extra:?}"
            );
            assert_eq!(
                env.get("GIT_CONFIG_KEY_0").map(String::as_str),
                Some("credential.helper"),
                "{extra:?}"
            );
        }
    }
}
