//! The Desk's session (ts-0459-nj; 0.11, The Desk): one long-lived Claude Code session per board, in the board's own
//! folder, that a person talks to. It coordinates work and edits no code.
//!
//! It runs as a phase, in a terminal its shim holds, so it outlives the app and a daemon that restarts, and
//! `run.take_over` shows it like any other terminal. It is not a run: it has no task, no worktree, no row in the store
//! and no run marker, so no stop finds it and nothing takes it for a run's agent.
//!
//! The daemon knows its calls by its process ([`Desks`]). What is registered is its shim, whose pid the daemon has
//! before the session exists, and the list is held while the shim starts, so no call of the session can be judged
//! before the session is known.
//!
//! A session that ended is started again by the next [`open`], with the same conversation when Claude still has it.

use crate::adapters::claude::desk::{desk_argv, has_transcript, session_argv};
use crate::adapters::claude::launch::SUBPROCESS_SCRUB_VAR;
use crate::adapters::claude::{PROGRAM, env_strip};
use crate::ask_runner::BaseSource;
use crate::auth::Desks;
use crate::base_env::BaseEnvironment;
use crate::env_keep;
use crate::file_run::collide_path::{link_dir, path_with_first};
use crate::file_run::{find_on_path, new_uuid};
use crate::git_fetch::fnv1a;
use crate::phases::{PhaseKey, PhaseSpec, Phases};
use crate::plan_session::{PLAN_SESSION_VAR, planning_charter};
use crate::shim::{ChildStdio, files as shim_files};
use collide_core::owner::{DeskFocus, DeskScreen};
use collide_core::state::PhaseState;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What the folder of a board's Desk starts with, beside the runs' folders.
const PREFIX: &str = "desk-";

/// How long after its last sync a window still counts as showing a board. It syncs every 2 s.
const WINDOW_GONE: Duration = Duration::from_secs(10);

/// One board's side of the window and its Desk (ts-0498-hb): what the window shares, and the focus the Desk waits to
/// hand it. Held in memory only.
#[derive(Default)]
pub struct DeskView {
    pub screen: Option<DeskScreen>,
    pub focus: Option<DeskFocus>,
    /// When the window last synced.
    pub seen: Option<Instant>,
}

impl DeskView {
    /// Records what the window shows at `now`, and hands over the focus that waits for it. A focus the window did not
    /// take while the view was open is dropped: it was asked of a board the window has since left.
    pub fn sync(&mut self, screen: Option<DeskScreen>, now: Instant) -> Option<DeskFocus> {
        if !self.is_open(now) {
            self.focus = None;
        }
        self.screen = screen;
        self.seen = Some(now);
        self.focus.take()
    }

    pub fn is_open(&self, now: Instant) -> bool {
        self.seen
            .is_some_and(|seen| now.saturating_duration_since(seen) < WINDOW_GONE)
    }
}

/// What the daemon lends the Desk.
pub struct DeskHost {
    pub phases: Phases,
    pub desks: Arc<Desks>,
    pub base: BaseSource,
    pub home: Option<PathBuf>,
    pub runs_dir: PathBuf,
    /// The `collide` binary, put first on the session's `PATH`.
    pub collide: Option<PathBuf>,
    pub log: Arc<dyn Fn(&str) + Send + Sync>,
}

/// The session of a board's Desk that runs now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeskSession {
    pub key: PhaseKey,
    pub session_id: String,
}

/// Whether a phase is a Desk's session, and so no run's.
pub fn is_desk(key: &PhaseKey) -> bool {
    key.run.starts_with(PREFIX)
}

/// The Desk of `board`, whose folder is `root`. Starts its session when none runs. The error is Collide's own words.
pub fn open(host: &DeskHost, board: &str, root: &Path) -> Result<DeskSession, String> {
    open_as(host, board, root, &format!("{PREFIX}{board}"), None)
}

/// What a planning session is started with.
struct Planning<'a> {
    proposal: &'a str,
    words: Option<&'a str>,
}

/// The planning session of `proposal` (ts-0433-fz): a Desk's session of its own, under the Desk's prefix, so it is
/// judged, kept and resumed like the Desk.
pub fn open_plan(
    host: &DeskHost,
    board: &str,
    root: &Path,
    proposal: &str,
    words: Option<&str>,
    agent: Option<&str>,
) -> Result<DeskSession, String> {
    if let Some(chosen) = agent.map(str::trim).filter(|a| !a.is_empty())
        && chosen != "claude"
    {
        return Err(format!(
            "agent `{chosen}` cannot run a planning session yet (only `claude` is supported)"
        ));
    }
    // The id names a folder and goes into the charter, so it is held to what an id is made of.
    let shaped = proposal.starts_with("pr-")
        && proposal.len() <= 64
        && proposal
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !shaped {
        return Err(format!("`{proposal}` is not the id of a proposal"));
    }
    let run = plan_run(board, proposal);
    let words = words.map(str::trim).filter(|words| !words.is_empty());
    open_as(host, board, root, &run, Some(Planning { proposal, words }))
}

/// The run name of the planning session on `proposal`. A digest, because the run names a folder that holds the shim's
/// socket, whose path is limited; and a fixed one, so a later daemon or build finds the session again.
fn plan_run(board: &str, proposal: &str) -> String {
    format!("{PREFIX}p-{:08x}", fnv1a(&format!("{board}/{proposal}")))
}

fn open_as(
    host: &DeskHost,
    board: &str,
    root: &Path,
    run: &str,
    planning: Option<Planning<'_>>,
) -> Result<DeskSession, String> {
    // Read before the list is locked: the first capture waits for the person's login shell, and callers must not.
    let base =
        (host.base)().ok_or_else(|| "the base environment was not captured in time".to_string())?;
    // One at a time: the list is locked until the session is in it, so two windows open one Desk.
    host.desks.while_starting_session(run, || {
        if let Some(live) = live_session(&host.phases, run)? {
            return Ok((live, None));
        }
        let session = start(host, base, run, board, root, planning)?;
        let shim = host.phases.shim_pid(&session.key);
        Ok((session, shim))
    })
}

/// Metadata recovered from a live board Desk session's persisted shim spec (excluding planning sessions).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedDesk {
    pub key: PhaseKey,
    pub board: String,
    pub root: PathBuf,
    pub session_id: String,
}

/// Reads the board, checkout root, and Claude session id from a live board Desk phase directory.
/// Returns `None` for non-Desk phases, planning sessions, or specs missing required fields.
pub fn adopted_desk(phases: &Phases, key: &PhaseKey) -> Option<AdoptedDesk> {
    if !is_desk(key) {
        return None;
    }
    let text = fs::read(phases.phase_dir(key).join(shim_files::SPEC)).ok()?;
    let spec: serde_json::Value = serde_json::from_slice(&text).ok()?;
    let is_planning = spec
        .get("env")
        .and_then(|e| e.get(PLAN_SESSION_VAR))
        .and_then(serde_json::Value::as_str)
        .is_some_and(|v| !v.is_empty());
    if is_planning {
        return None;
    }
    let board = spec
        .get("env")
        .and_then(|e| e.get(crate::desk_cli::BOARD_ENV))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| key.run.strip_prefix(PREFIX).map(str::to_string))?;
    let root = spec
        .get("cwd")
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)?;
    let session_id = spec
        .get("args")
        .and_then(serde_json::Value::as_array)
        .and_then(|args| args.get(1))
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)?;
    Some(AdoptedDesk {
        key: key.clone(),
        board,
        root,
        session_id,
    })
}

/// Takes every Desk that a daemon before this one started, and that still runs, to be a Desk. Called before the daemon
/// takes a connection.
pub fn know_again(phases: &Phases, desks: &Desks) -> Vec<PhaseKey> {
    let mut unknown = Vec::new();
    for key in phases.live_keys().into_iter().filter(is_desk) {
        if !phases
            .shim_pid(&key)
            .is_some_and(|pid| desks.add_session(pid, &key.run))
        {
            unknown.push(key);
        }
    }
    unknown
}

fn live_session(phases: &Phases, run: &str) -> Result<Option<DeskSession>, String> {
    for (phase, state) in phases.run_phases(run) {
        if matches!(state, PhaseState::Pending {} | PhaseState::Running {}) {
            let key = PhaseKey::new(run, &phase).map_err(|error| error.to_string())?;
            let session_id = session_in(&phases.phase_dir(&key)).unwrap_or_default();
            return Ok(Some(DeskSession { key, session_id }));
        }
    }
    Ok(None)
}

fn start(
    host: &DeskHost,
    base: BaseEnvironment,
    run: &str,
    board: &str,
    root: &Path,
    planning: Option<Planning<'_>>,
) -> Result<DeskSession, String> {
    let program = find_on_path(PROGRAM, base.vars.get("PATH").map(String::as_str))
        .ok_or_else(|| format!("{PROGRAM} was not found on PATH"))?;
    let keep = env_keep::read(host.home.as_deref(), Some(board))
        .map_err(|message| format!("the keep list of the scrub: {message}"))?;
    let extra = BTreeMap::from([
        (SUBPROCESS_SCRUB_VAR.to_string(), "1".to_string()),
        ("TERM".to_string(), "xterm-256color".to_string()),
    ]);
    let mut scrubbed = base.for_scrubbed_child(&env_strip(), &keep, &extra);
    // A daemon that was started by a run's agent would hand its marker on, and the Desk would be that run's agent.
    scrubbed.env.remove(crate::stop::RUN_MARKER);
    let board_env = crate::desk_cli::BOARD_ENV.to_string();
    scrubbed.env.insert(board_env, board.to_string());
    // Set for a planning session only, and never handed on to another Desk.
    scrubbed.env.remove(PLAN_SESSION_VAR);
    if planning.is_some() {
        scrubbed
            .env
            .insert(PLAN_SESSION_VAR.to_string(), "1".to_string());
    }

    let run_dir = host.runs_dir.join(run);
    let last = last_number(&run_dir);
    let key = PhaseKey::new(run, &format!("s{}", last + 1)).map_err(|error| error.to_string())?;
    let before = (last > 0)
        .then(|| session_in(&run_dir.join(format!("s{last}"))))
        .flatten()
        .filter(|id| has_transcript(host.home.as_deref(), root, id));
    let (flag, session_id) = match before {
        Some(id) => ("--resume", id),
        None => (
            "--session-id",
            new_uuid().map_err(|error| format!("making a session id: {error}"))?,
        ),
    };
    if let Some(collide) = &host.collide {
        fs::create_dir_all(&run_dir)
            .map_err(|error| format!("making the Desk's folder: {error}"))?;
        let first = link_dir(&run_dir, collide)
            .map_err(|error| format!("putting `collide` on the Desk's PATH: {error}"))?;
        let path = path_with_first(&first, scrubbed.env.get("PATH").map(String::as_str))
            .map_err(|error| format!("putting `collide` on the Desk's PATH: {error}"))?;
        scrubbed.env.insert("PATH".to_string(), path);
    }
    let spec = PhaseSpec {
        program,
        args: match &planning {
            None => desk_argv(flag, &session_id),
            Some(plan) => session_argv(
                flag,
                &session_id,
                &planning_charter(plan.proposal),
                // A resumed conversation already holds the words.
                plan.words.filter(|_| flag == "--session-id"),
            ),
        },
        env: scrubbed.env,
        cwd: root.to_path_buf(),
        stdio: ChildStdio::Pty { rows: 24, cols: 80 },
    };
    host.phases
        .start_phase(&key, &spec)
        .map_err(|error| format!("starting the Desk: {error}"))?;
    (host.log)(&format!(
        "the Desk of board {board} started as {key}; names stripped from its environment: {}",
        if scrubbed.removed.is_empty() {
            "none".to_string()
        } else {
            scrubbed.removed.join(", ")
        }
    ));
    Ok(DeskSession { key, session_id })
}

/// The number of the last session in the Desk's folder, 0 when there was none.
fn last_number(run_dir: &Path) -> u32 {
    let Ok(entries) = fs::read_dir(run_dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.strip_prefix('s')?.parse().ok())
        .max()
        .unwrap_or(0)
}

/// The id a session was started with, from the launch line its shim was given.
fn session_in(phase_dir: &Path) -> Option<String> {
    let text = fs::read(phase_dir.join(shim_files::SPEC)).ok()?;
    let spec: serde_json::Value = serde_json::from_slice(&text).ok()?;
    let args = spec.get("args")?.as_array()?;
    Some(args.get(1)?.as_str()?.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_window_that_stopped_syncing_shows_no_board() {
        let now = super::Instant::now();
        let mut view = super::DeskView::default();
        assert!(!view.is_open(now));
        view.seen = Some(now);
        assert!(view.is_open(now));
        assert!(!view.is_open(now + super::WINDOW_GONE));
    }

    #[test]
    fn a_focus_the_window_did_not_take_while_open_is_dropped() {
        let focus = DeskFocus {
            label: "Desk".to_string(),
            entries: Vec::new(),
        };
        let now = Instant::now();
        let mut view = super::DeskView::default();
        view.sync(None, now);
        view.focus = Some(focus.clone());
        assert_eq!(view.sync(None, now), Some(focus.clone()));
        view.focus = Some(focus);
        assert_eq!(view.sync(None, now + super::WINDOW_GONE), None);
    }

    use super::*;
    use collide_core::owner::DeskFocus;

    #[test]
    fn a_run_is_not_a_desk() {
        assert!(is_desk(&PhaseKey::new("desk-board-3", "s1").unwrap()));
        assert!(!is_desk(&PhaseKey::new("run-1-0", "build").unwrap()));
    }

    #[test]
    fn a_planning_run_is_short_fixed_and_its_own() {
        let run = plan_run("board-abcdef", "pr-0001-aa");
        // Pinned: a changed name would lose the sessions of an earlier build.
        assert_eq!(run, "desk-p-69e9ed3d");
        assert_ne!(run, plan_run("board-abcdef", "pr-0002-aa"));
        assert_ne!(run, plan_run("board-abcdeg", "pr-0001-aa"));
        assert!(is_desk(&PhaseKey::new(&run, "s1").unwrap()));

        let socket =
            Path::new("/Users/bartholomew.featherston/Library/Application Support/Collide/runs")
                .join(&run)
                .join("s999")
                .join(shim_files::SOCKET_DIR)
                .join(shim_files::SOCKET);
        crate::auth::check_socket_path(&socket).unwrap();
    }
}
