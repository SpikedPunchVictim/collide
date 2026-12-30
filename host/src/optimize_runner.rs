//! Runs Optimize… research agents outside the store of runs (ts-0448-az; 0.11; notes 24, 27 and 28).
//!
//! Unlike a run phase (or even an ask, which uses `Phases` and appends `PhaseTransition` rows to the SQLite store),
//! Optimize spawns Claude directly in its own process group with a scrubbed environment, stdin closed after sending
//! the prompt, and stdout parsed through [`ClaudeSession`]. That keeps both the repository and the store of runs
//! completely unchanged after an Optimize call.

use crate::adapters::claude::env_strip;
use crate::adapters::claude::optimize::{
    OptimizeProfile, check_optimize_agent, optimize_launch_spec, remove_optimize_folder,
    resolve_optimize_budget, resolve_optimize_timeout, write_optimize_settings,
};
use crate::adapters::claude::session::ClaudeSession;
use crate::agent_checks::read_folder;
use crate::base_env::BaseEnvironment;
use crate::env_keep;
use crate::file_run::layered_env;
use crate::metrics_store::Span;
use crate::os::process;
use crate::secret_store::SecretStore;
use crate::tool_calls::ToolCallRow;
use collide_core::adapter::{AgentSession, ExitInfo, PhaseFailure, PhaseOutcome};
use collide_core::agent::{AgentEvent, Money, SessionStart, Usage, UsageQuality, UsageScope};
use collide_core::agent_layers::AgentView;
use collide_core::optimize::{
    OptimizeCost, OptimizeEnd, OptimizeOutcome, parse_optimize_answer,
};
use collide_core::profile::RoleConfig;
use collide_core::shim::{ExitEnd, ExitRecord, SHIM_PROTOCOL};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The model used if an entry names none.
const DEFAULT_MODEL: &str = "haiku";

/// Poll interval while waiting for exit, cancellation, or timeout.
const POLL: Duration = Duration::from_millis(50);

/// Maximum stderr bytes kept for failure messages.
const MAX_STDERR_BYTES: usize = 8 * 1024;

/// A callback that delivers the final [`OptimizeOutcome`].
pub type OptimizeSink = Arc<dyn Fn(OptimizeOutcome) + Send + Sync>;

/// One line for the daemon's log.
pub type Logger = Arc<dyn Fn(&str) + Send + Sync>;

/// The base environment supplier.
pub type BaseSource = Arc<dyn Fn() -> Option<BaseEnvironment> + Send + Sync>;

/// Daemon services borrowed by an Optimize run.
#[derive(Clone)]
pub struct OptimizeHost {
    pub secrets: Arc<dyn SecretStore>,
    pub base: BaseSource,
    pub home: Option<PathBuf>,
    /// Folder beside `runs/` where temporary `settings.json` files live (`optimizes/`).
    pub optimizes_dir: PathBuf,
    pub log: Logger,
}

/// A validated Optimize request ready to run on a background thread.
pub struct OptimizePlan {
    pub optimize_id: String,
    pub board: String,
    pub board_root: PathBuf,
    pub run: String,
    pub phase: Option<String>,
    pub step: String,
    pub facts: String,
    pub prompt: String,
    pub agent: AgentView,
    pub no_spend_cap: bool,
    pub no_time_limit: bool,
    pub web_search: bool,
}

/// Registry of running Optimize jobs so cancel, disconnect, and daemon shutdown stop their process groups.
#[derive(Default)]
pub struct OptimizeRegistry {
    live: Mutex<BTreeMap<String, Arc<LiveOptimize>>>,
}

pub struct LiveOptimize {
    connection: u64,
    cancel: AtomicBool,
}

impl OptimizeRegistry {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Arc<LiveOptimize>>> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn admit(&self, id: &str, connection: u64) -> Option<Arc<LiveOptimize>> {
        let mut live = self.lock();
        if live.contains_key(id) {
            return None;
        }
        let entry = Arc::new(LiveOptimize {
            connection,
            cancel: AtomicBool::new(false),
        });
        live.insert(id.to_string(), entry.clone());
        Some(entry)
    }

    pub fn finish(&self, id: &str) {
        self.lock().remove(id);
    }

    pub fn cancel(&self, id: &str) {
        if let Some(entry) = self.lock().get(id) {
            entry.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn cancel_connection(&self, connection: u64) {
        for entry in self.lock().values().filter(|e| e.connection == connection) {
            entry.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn cancel_all(&self) {
        for entry in self.lock().values() {
            entry.cancel.store(true, Ordering::SeqCst);
        }
    }

    pub fn wait_idle(&self, within: Duration) -> bool {
        let until = Instant::now() + within;
        while Instant::now() < until {
            if self.lock().is_empty() {
                return true;
            }
            std::thread::sleep(POLL);
        }
        self.lock().is_empty()
    }
}

/// Folder beside `runs/` for Optimize's temporary `settings.json`.
pub fn optimizes_dir_beside(runs_dir: &Path) -> PathBuf {
    runs_dir.with_file_name("optimizes")
}

/// Builds a concise, privacy-safe summary of the selected step's timings and reduced commands.
pub fn build_step_facts(
    run: &str,
    phase: Option<&str>,
    step: &str,
    tool_filter: Option<&str>,
    calls: &[ToolCallRow],
    _spans: &[Span],
) -> (String, String) {
    let scope = phase.map_or_else(|| "whole run".to_string(), |p| format!("phase {p}"));
    let scoped: Vec<&ToolCallRow> = calls
        .iter()
        .filter(|row| phase.is_none_or(|p| row.phase == p))
        .collect();
    let total_tool_ms: u64 = scoped
        .iter()
        .filter_map(|row| duration_of(row))
        .sum();
    let matching: Vec<&&ToolCallRow> = scoped
        .iter()
        .filter(|row| row_matches(row, step, tool_filter))
        .collect();
    let count = matching.len();
    let mut durations: Vec<u64> = matching.iter().filter_map(|row| duration_of(row)).collect();
    durations.sort_unstable();
    let step_ms: u64 = durations.iter().sum();
    let slowest_ms = durations.last().copied();
    let errors = matching.iter().filter(|row| row.failed || row.refused).count();
    let share = if total_tool_ms == 0 {
        0
    } else {
        (step_ms * 100) / total_tool_ms
    };
    let mut commands: Vec<String> = Vec::new();
    for row in &matching {
        if let Some(cmd) = &row.command
            && !commands.contains(cmd)
        {
            commands.push(cmd.clone());
        }
    }
    let facts = format!(
        "{count} call{} in {run}'s {scope}, {} in all ({share}% of tool time), slowest {}, {errors} error{}.",
        if count == 1 { "" } else { "s" },
        fmt_ms(step_ms),
        slowest_ms.map_or_else(|| "not reported".to_string(), fmt_ms),
        if errors == 1 { "" } else { "s" },
    );
    let cmd_block = if commands.is_empty() {
        String::new()
    } else {
        format!(
            "\nReduced commands observed:\n{}",
            commands
                .iter()
                .map(|c| format!("- {c}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let prompt = format!(
        "Optimize step `{step}` from run `{run}` ({scope}).\n\
         Timings: {facts}{cmd_block}\n\
         Inspect the repo's workflow definition and build/test settings in the current directory to find faster ways \
         to run this step. Do not edit files or start runs. Return ONLY the JSON object described in your instructions."
    );
    (facts, prompt)
}

fn duration_of(row: &ToolCallRow) -> Option<u64> {
    let start = u64::try_from(row.started_ms).unwrap_or(0);
    row.ended_ms
        .map(|end| u64::try_from(end).unwrap_or(0).saturating_sub(start))
}

fn row_matches(row: &ToolCallRow, step: &str, tool_filter: Option<&str>) -> bool {
    let name = row_name(row);
    if name == step {
        return true;
    }
    if step == "Bash" || step.starts_with("Bash · ") {
        return false;
    }
    if let Some(tool) = tool_filter {
        return row.tool.as_deref() == Some(tool);
    }
    row.tool.as_deref() == Some(step)
}

fn row_name(row: &ToolCallRow) -> String {
    let tool = row.tool.as_deref().unwrap_or("unnamed tool");
    if tool != "Bash" {
        return tool.to_string();
    }
    let Some(command) = row.command.as_deref() else {
        return tool.to_string();
    };
    let mut executables: Vec<&str> = Vec::new();
    for part in command.split("; ") {
        if let Some(exec) = part.split(' ').next()
            && !executables.contains(&exec)
        {
            executables.push(exec);
        }
    }
    format!("Bash · {}", executables.join(", "))
}

fn fmt_ms(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        let secs = (ms + 500) / 1000;
        format!("{} m {} s", secs / 60, secs % 60)
    }
}

/// Spawns the Optimize worker thread. Always clears the id from `registry` and calls `sink` once on completion.
pub fn spawn_optimize(
    host: OptimizeHost,
    registry: Arc<OptimizeRegistry>,
    live: Arc<LiveOptimize>,
    plan: OptimizePlan,
    sink: OptimizeSink,
) -> std::io::Result<()> {
    let id = plan.optimize_id.clone();
    let reg = registry.clone();
    std::thread::Builder::new()
        .name("collide-optimize".to_string())
        .spawn(move || {
            let outcome = run_optimize(&host, &live, &plan);
            reg.finish(&plan.optimize_id);
            sink(outcome);
        })
        .map(|_| ())
        .inspect_err(|_| {
            registry.finish(&id);
        })
}

/// Runs one Optimize research job synchronously and returns its outcome.
pub fn run_optimize(host: &OptimizeHost, live: &LiveOptimize, plan: &OptimizePlan) -> OptimizeOutcome {
    let started = Instant::now();
    let (budget_usd, budget_from_repo) = resolve_optimize_budget(&plan.agent, plan.no_spend_cap);
    let timeout = resolve_optimize_timeout(&plan.agent, plan.no_time_limit);
    let dir = host.optimizes_dir.join(&plan.optimize_id);
    let log = |msg: &str| (host.log)(&format!("optimize {}: {msg}", plan.optimize_id));

    let run_result = execute(host, live, plan, &dir, budget_usd, timeout, &log);
    let _ = remove_optimize_folder(&dir);

    let (end, usage, files_read, web_searches) = run_result;
    let cost = match usage.as_ref().and_then(|u| u.cost.clone()) {
        Some(cost) => OptimizeCost::Reported { cost },
        None => OptimizeCost::NotReported {},
    };
    let quality = usage
        .as_ref()
        .map_or(UsageQuality::Unreported, |u| u.quality);
    OptimizeOutcome {
        optimize_id: plan.optimize_id.clone(),
        run: plan.run.clone(),
        phase: plan.phase.clone(),
        step: plan.step.clone(),
        end,
        cost,
        quality,
        duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        files_read,
        web_searches,
        budget_usd,
        budget_from_repo,
    }
}

fn execute(
    host: &OptimizeHost,
    live: &LiveOptimize,
    plan: &OptimizePlan,
    dir: &Path,
    budget_usd: Option<f64>,
    timeout: Option<Duration>,
    log: &dyn Fn(&str),
) -> (OptimizeEnd, Option<Usage>, u64, u64) {
    let entry = &plan.agent.entry;
    let mut read: Vec<PathBuf> = entry
        .read
        .iter()
        .flatten()
        .filter_map(|folder| read_folder(folder, Some(plan.board_root.as_path())))
        .collect();
    if read.is_empty() {
        read.push(plan.board_root.clone());
    }
    let profile = OptimizeProfile {
        model: entry
            .model
            .clone()
            .unwrap_or_else(|| DEFAULT_MODEL.to_string()),
        read,
        config: entry.config.unwrap_or(RoleConfig::None),
        budget_usd,
        web_search: plan.web_search,
        dir: dir.to_path_buf(),
    };
    let spec = match optimize_launch_spec(&profile) {
        Ok(spec) => spec,
        Err(error) => return (OptimizeEnd::Failed { text: error.to_string() }, None, 0, 0),
    };
    let Some(base) = (host.base)() else {
        return (
            OptimizeEnd::Failed {
                text: "the base environment was not captured in time".to_string(),
            },
            None,
            0,
            0,
        );
    };
    let program = match check_optimize_agent(&plan.agent, base.vars.get("PATH").map(String::as_str)) {
        Ok(program) => program,
        Err(error) => return (OptimizeEnd::Failed { text: error.to_string() }, None, 0, 0),
    };
    let keep = match env_keep::read(host.home.as_deref(), Some(&plan.board)) {
        Ok(keep) => keep,
        Err(message) => {
            return (
                OptimizeEnd::Failed {
                    text: format!("the keep list of the scrub: {message}"),
                },
                None,
                0,
                0,
            );
        }
    };
    if let Err(error) = write_optimize_settings(dir) {
        return (
            OptimizeEnd::Failed {
                text: error.to_string(),
            },
            None,
            0,
            0,
        );
    }
    let mut extra = layered_env(
        &entry.env.clone().unwrap_or_default(),
        &spec.env,
        &plan.optimize_id,
        wall_ms().saturating_mul(1000),
    );
    for (name, item) in entry.secrets.iter().flatten() {
        match host.secrets.get(item) {
            Ok(secret) => {
                extra.insert(name.clone(), secret.expose().to_string());
            }
            Err(error) => {
                return (
                    OptimizeEnd::Failed {
                        text: error.to_string(),
                    },
                    None,
                    0,
                    0,
                );
            }
        }
    }
    let scrubbed = base.for_scrubbed_child(&env_strip(), &keep, &extra);

    let mut command = Command::new(&program);
    command
        .args(&spec.argv)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(&scrubbed.env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match process::spawn_in_group(&mut command) {
        Ok(child) => child,
        Err(error) => {
            return (
                OptimizeEnd::Failed {
                    text: format!("starting the agent: {error}"),
                },
                None,
                0,
                0,
            );
        }
    };
    let pid = child.id();
    log(&format!(
        "started {} (budget={budget_usd:?}, from_repo={}, timeout={timeout:?})",
        program.display(),
        plan.agent.layer("budget_usd") == collide_core::owner::SettingLayer::Repo
    ));

    if let Some(mut stdin) = child.stdin.take() {
        let prompt_bytes = plan.prompt.clone().into_bytes();
        let _ = std::thread::Builder::new()
            .name("collide-opt-in".to_string())
            .spawn(move || {
                let _ = stdin.write_all(&prompt_bytes);
                let _ = stdin.flush();
                drop(stdin);
            });
    }

    let (line_tx, line_rx) = mpsc::channel::<Vec<u8>>();
    let stdout_handle = child.stdout.take().map(|stdout| {
        std::thread::Builder::new()
            .name("collide-opt-out".to_string())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                let mut buf = Vec::new();
                while let Ok(read) = reader.read_until(b'\n', &mut buf) {
                    if read == 0 {
                        break;
                    }
                    let line = std::mem::take(&mut buf);
                    if line_tx.send(line).is_err() {
                        break;
                    }
                }
            })
            .ok()
    });

    let stderr_handle = child.stderr.take().map(|stderr| {
        std::thread::Builder::new()
            .name("collide-opt-err".to_string())
            .spawn(move || {
                let mut buf = Vec::new();
                let _ = stderr.take((MAX_STDERR_BYTES as u64) * 4).read_to_end(&mut buf);
                if buf.len() > MAX_STDERR_BYTES {
                    buf.drain(..buf.len() - MAX_STDERR_BYTES);
                }
                buf
            })
            .ok()
    });

    let mut session = ClaudeSession::new(SessionStart::AgentAssigned {});
    let mut files_read: u64 = 0;
    let mut web_searches: u64 = 0;
    let mut final_report: Option<String> = None;
    let mut last_message: Option<String> = None;
    let mut own_usage: Option<Usage> = None;
    let mut running_total: Option<Usage> = None;

    let mut consume = |line: &[u8]| {
        let trimmed = line.strip_suffix(b"\n").unwrap_or(line);
        let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);
        if trimmed.is_empty() {
            return;
        }
        let step = session.feed(trimmed, wall_ms().saturating_mul(1_000_000));
        for stamped in step.events {
            match stamped.event {
                AgentEvent::ToolCall { tool: Some(ref t), .. } => {
                    if matches!(t.as_str(), "Read" | "Grep" | "Glob") {
                        files_read += 1;
                    } else if t == "WebSearch" {
                        web_searches += 1;
                    }
                }
                AgentEvent::FinalReport { text, .. } => {
                    final_report = Some(text);
                }
                AgentEvent::Message { text, .. } => {
                    last_message = Some(text);
                }
                AgentEvent::Usage { usage } => {
                    if usage.scope == UsageScope::RunningTotal {
                        running_total = Some(usage);
                    } else {
                        own_usage = Some(usage);
                    }
                }
                _ => {}
            }
        }
    };

    let started = Instant::now();
    let mut stopped_reason: Option<StoppedReason> = None;
    let exit_code = loop {
        while let Ok(line) = line_rx.try_recv() {
            consume(&line);
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {}
            Err(_) => break None,
        }
        if live.cancel.load(Ordering::SeqCst) {
            stopped_reason = Some(StoppedReason::Cancelled);
            process::kill_group(pid);
            let _ = child.kill();
            let code = child.wait().ok().and_then(|s| s.code());
            break code;
        }
        if let Some(limit) = timeout
            && started.elapsed() >= limit
        {
            stopped_reason = Some(StoppedReason::TimedOut(limit));
            process::kill_group(pid);
            let _ = child.kill();
            let code = child.wait().ok().and_then(|s| s.code());
            break code;
        }
        std::thread::sleep(POLL);
    };
    process::forget_group(pid);

    if let Some(Some(handle)) = stdout_handle {
        let _ = handle.join();
    }
    while let Ok(line) = line_rx.try_recv() {
        consume(&line);
    }
    let stderr = stderr_handle
        .flatten()
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr_tail = String::from_utf8_lossy(&stderr).trim().to_string();
    let exit_record = exit_code.map(|code| ExitRecord {
        protocol: SHIM_PROTOCOL,
        end: ExitEnd::Exited { code },
        cpu_user_us: 0,
        cpu_system_us: 0,
        max_rss_bytes: 0,
    });

    let finished = session.finish(&ExitInfo {
        record: exit_record,
        stderr_tail: stderr_tail.clone(),
    });
    for stamped in finished.step.events {
        if let AgentEvent::Usage { usage } = stamped.event {
            if usage.scope == UsageScope::RunningTotal {
                running_total = Some(usage);
            } else {
                own_usage = Some(usage);
            }
        }
    }
    let usage = match (own_usage, running_total) {
        (Some(mut own), Some(last)) => {
            if own.cost.is_none() && last.scope == UsageScope::RunningTotal {
                own.cost = last.cost;
            }
            Some(own)
        }
        (own, last) => own.or(last),
    };

    let end = match stopped_reason {
        Some(StoppedReason::Cancelled) => OptimizeEnd::Cancelled {},
        Some(StoppedReason::TimedOut(limit)) => OptimizeEnd::TimedOut {
            after_s: limit.as_secs(),
        },
        None => match finished.outcome {
            PhaseOutcome::Failed {
                cause: PhaseFailure::Budget,
            } => match budget_usd {
                Some(amount) => OptimizeEnd::StoppedAtBudget {
                    budget: Money {
                        amount,
                        currency: "USD".to_string(),
                    },
                },
                None => OptimizeEnd::Failed {
                    text: "the agent stopped at a budget, and no budget was set".to_string(),
                },
            },
            PhaseOutcome::Failed { cause } => {
                let reason = format!("{cause:?}");
                OptimizeEnd::Failed {
                    text: if stderr_tail.is_empty() {
                        format!("agent error: {reason}")
                    } else {
                        format!("agent error: {reason} ({stderr_tail})")
                    },
                }
            }
            PhaseOutcome::Stopped => OptimizeEnd::Cancelled {},
            PhaseOutcome::Lost => OptimizeEnd::Failed {
                text: "the optimize agent ended unexpectedly".to_string(),
            },
            PhaseOutcome::Ended => {
                let raw_text = final_report.or(last_message).unwrap_or_default();
                match parse_optimize_answer(&raw_text) {
                    Ok(answer) => OptimizeEnd::Finished { answer },
                    Err(problem) => OptimizeEnd::InvalidAnswer { problem, raw_text },
                }
            }
        },
    };
    (end, usage, files_read, web_searches)
}

#[derive(Clone, Copy)]
enum StoppedReason {
    Cancelled,
    TimedOut(Duration),
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}
