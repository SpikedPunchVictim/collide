//! The hook executor (0.5, Hook protocol; Stage 7): the real [`HookRunner`] of `core`. One hook is one command per call:
//!
//! - **argv only, never a shell string.** No templating into argv. Task text reaches a hook only as JSON on stdin,
//!   with the pack's settings as `config` (secrets included): settings never travel in the environment, because
//!   `ps -E` reads a same-user process's environment.
//! - **The environment** is the caller's base environment (scrubbed for gates/phase hooks, full for trusted provider
//!   writes and `integrate`) plus `COLLIDE_RESULT`, `COLLIDE_REPORT`, `COLLIDE_REPORT_OWN` and `COLLIDE_PACK_DATA`.
//! - **The result** is the file named by [`RESULT_VAR`], and the status in it is the verdict. A non-zero exit, or a
//!   missing or invalid file, is `error`. [`read_result`] reads the file (capped) and gives it to [`effective_result`].
//! - **cwd** is the workspace for phase hooks and gates, and the line root for `workspace.*`, `record`, `integrate`
//!   and point hooks.
//! - **Shim & containment:** every hook runs under [`Shim`] (with optional Stage 3f [`ContainmentSpec`]) so timeout
//!   escalation (`SIGTERM` → `grace` → `SIGKILL`), logs, and survivor cleanup cover it.

use crate::report_cli::{REPORT_OWN_VAR, REPORT_VAR};
use crate::shim::{ChildStdio, ContainmentSpec, Limits, Shim, ShimSpec};
use crate::stop::DEFAULT_GRACE;
use collide_core::hook::{HookKind, HookResult, HookStatus, OUTPUTS_MAX_BYTES, effective_result};
use collide_core::pack::SchemaObject;
use collide_core::ports::{HookRequest, HookRunError, HookRunner};
use collide_core::report::{ReportCollector, ReportSummary};
use collide_core::shim::{ExitEnd, StopSignal};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// The variable that names the result file. Its name is the plan's own.
pub const RESULT_VAR: &str = "COLLIDE_RESULT";

/// The variable that names a pack's data directory (0.7).
pub const PACK_DATA_VAR: &str = "COLLIDE_PACK_DATA";

/// The default `timeout:` of a point binding for a task point (0.5).
pub const TASK_POINT_TIMEOUT: Duration = Duration::from_secs(30);

/// The default `timeout:` of a point binding for a move point, which may scan files (0.5).
pub const MOVE_POINT_TIMEOUT: Duration = Duration::from_secs(120);

/// Maximum bytes read from `COLLIDE_RESULT` before refusing it (leaves room for JSON wrapper keys around `outputs`).
const RESULT_FILE_MAX_BYTES: usize = OUTPUTS_MAX_BYTES + 32 * 1024;

static INVOCATION_SEQ: AtomicU64 = AtomicU64::new(1);

/// What the executor starts: everything a hook sees, decided before anything runs, so it can be checked without a
/// process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCommand {
    /// The script and its arguments, never a shell string.
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    /// The environment to add to the base environment, after the adapter's strip.
    pub env: BTreeMap<String, String>,
    /// What the hook reads on stdin: the request's input as JSON.
    pub stdin_json: String,
    pub timeout: Duration,
    /// The time between SIGTERM and SIGKILL if the hook is stopped ([`DEFAULT_GRACE`] when the entry names none).
    pub grace: Duration,
    /// Where the hook's stdout and stderr go.
    pub stdout_log: PathBuf,
    pub stderr_log: PathBuf,
}

/// The executor. `run_dir` is the root directory under which per-invocation directories (result file, report files,
/// shim logs) are created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookExecutor {
    pub run_dir: PathBuf,
    /// Optional directory against which relative `entry.script` paths are resolved.
    pub pack_dir: Option<PathBuf>,
    /// Optional line root used as `cwd` when the hook runs outside a workspace.
    pub line_root: Option<PathBuf>,
    /// Optional pack data directory exported as `COLLIDE_PACK_DATA`.
    pub pack_data_dir: Option<PathBuf>,
    /// Base environment passed to the child (caller chooses scrubbed vs full).
    pub base_env: BTreeMap<String, String>,
    /// Optional Stage 3f whole-process containment attached to the hook's shim.
    pub containment: Option<ContainmentSpec>,
}

impl HookExecutor {
    pub fn new(run_dir: impl Into<PathBuf>) -> Self {
        let mut base_env = BTreeMap::new();
        if let Ok(path) = std::env::var("PATH") {
            base_env.insert("PATH".to_string(), path);
        }
        if let Ok(home) = std::env::var("HOME") {
            base_env.insert("HOME".to_string(), home);
        }
        Self {
            run_dir: run_dir.into(),
            pack_dir: None,
            line_root: None,
            pack_data_dir: None,
            base_env,
            containment: None,
        }
    }

    pub fn with_pack_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.pack_dir = Some(dir.into());
        self
    }

    pub fn with_line_root(mut self, dir: impl Into<PathBuf>) -> Self {
        self.line_root = Some(dir.into());
        self
    }

    pub fn with_pack_data_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.pack_data_dir = Some(dir.into());
        self
    }

    pub fn with_base_env(mut self, env: BTreeMap<String, String>) -> Self {
        self.base_env = env;
        self
    }

    pub fn with_containment(mut self, containment: ContainmentSpec) -> Self {
        self.containment = Some(containment);
        self
    }

    /// The grace a stopped hook gets between SIGTERM and SIGKILL when its entry names none.
    pub fn default_grace(&self) -> Duration {
        DEFAULT_GRACE
    }

    /// Runs one hook under `collide shim` and returns both its effective [`HookResult`] and aggregated
    /// [`ReportSummary`].
    pub fn run_with_report(
        &self,
        request: &HookRequest,
    ) -> Result<(HookResult, ReportSummary), HookRunError> {
        let seq = INVOCATION_SEQ.fetch_add(1, Ordering::Relaxed);
        let inv_dir = self.run_dir.join(format!("hook-{seq}"));
        fs::create_dir_all(&inv_dir).map_err(|error| HookRunError::NotStarted {
            message: format!("creating hook dir `{}`: {error}", inv_dir.display()),
        })?;

        let mut cmd = hook_command_in(
            request,
            &inv_dir,
            self.pack_dir.as_deref(),
            self.line_root.as_deref(),
            self.pack_data_dir.as_deref(),
        );
        let mut env = self.base_env.clone();
        env.extend(cmd.env.clone());
        let (program, args) = cmd
            .argv
            .split_first()
            .ok_or_else(|| HookRunError::NotStarted {
                message: "hook argv is empty".to_string(),
            })?;

        let result_path = inv_dir.join("result.json");
        let report_path = inv_dir.join("report.jsonl");
        let report_own_path = inv_dir.join("report-own.jsonl");

        let spec = ShimSpec {
            program: PathBuf::from(program),
            args: args.to_vec(),
            env,
            cwd: cmd.cwd.clone(),
            run_dir: inv_dir.clone(),
            stdio: ChildStdio::Pipes,
            daemon: None,
            containment: self.containment.clone(),
        };

        let shim = Arc::new(Shim::start(&spec, Limits::default()).map_err(|error| {
            HookRunError::NotStarted {
                message: error.to_string(),
            }
        })?);

        // Deliver stdin JSON, then close stdin so the hook sees EOF.
        if !cmd.stdin_json.is_empty() {
            let _ = shim.write_to_child(cmd.stdin_json.as_bytes());
        }
        let _ = shim.close_stdin();

        // Wait on shim.finish() with timeout escalation (SIGTERM -> grace -> SIGKILL).
        let (tx, rx) = mpsc::channel();
        let finish_shim = Arc::clone(&shim);
        let waiter = thread::spawn(move || {
            let outcome = finish_shim.finish();
            let _ = tx.send(outcome);
        });

        let timed_out;
        let finish_outcome = match rx.recv_timeout(cmd.timeout) {
            Ok(outcome) => {
                timed_out = false;
                outcome
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                timed_out = true;
                let _ = shim.signal_child(StopSignal::Term);
                match rx.recv_timeout(cmd.grace) {
                    Ok(outcome) => outcome,
                    Err(_) => {
                        let _ = shim.signal_child(StopSignal::Kill);
                        rx.recv().unwrap_or_else(|_| {
                            Err(crate::shim::ShimError::Reap {
                                pid: shim.identity().pid,
                                source: std::io::Error::other("waiter thread exited"),
                            })
                        })
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(HookRunError::Stopped);
            }
        };
        let _ = waiter.join();

        let summary = collect_reports(&report_own_path, &report_path);
        if timed_out {
            cmd.stdin_json.clear();
            return Ok((
                HookResult {
                    status: HookStatus::Error,
                    message: format!("hook timed out after {} ms", cmd.timeout.as_millis()),
                    outputs: BTreeMap::new(),
                    retry_after: None,
                },
                summary,
            ));
        }

        let outcome = finish_outcome.map_err(|error| HookRunError::NotStarted {
            message: error.to_string(),
        })?;
        let exit_zero = matches!(outcome.keeper.record().end, ExitEnd::Exited { code: 0 });
        let mut result = read_result(request.kind, exit_zero, &result_path);
        if result.status == HookStatus::Ok
            && !request.entry.outputs.is_empty()
            && let Err(problem) = validate_outputs(&result.outputs, &request.entry.outputs)
        {
            result = HookResult {
                status: HookStatus::Error,
                message: format!("hook output failed declared schema: {problem}"),
                outputs: BTreeMap::new(),
                retry_after: None,
            };
        }
        Ok((result, summary))
    }
}

/// The command for one request: argv from the entry's script, the JSON the hook reads, the environment and the two
/// logs in `run_dir`.
pub fn hook_command(request: &HookRequest, run_dir: &Path) -> HookCommand {
    hook_command_in(request, run_dir, None, None, None)
}

fn hook_command_in(
    request: &HookRequest,
    run_dir: &Path,
    pack_dir: Option<&Path>,
    line_root: Option<&Path>,
    pack_data_dir: Option<&Path>,
) -> HookCommand {
    let raw_script = Path::new(&request.entry.script);
    let script_path = if raw_script.is_absolute() {
        raw_script.to_path_buf()
    } else if let Some(base) = pack_dir {
        base.join(raw_script)
    } else {
        raw_script.to_path_buf()
    };
    let ext = script_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    let argv = if matches!(ext, "js" | "mjs" | "cjs" | "ts") {
        vec![
            "node".to_string(),
            script_path.to_string_lossy().into_owned(),
        ]
    } else {
        vec![script_path.to_string_lossy().into_owned()]
    };

    let cwd = match request.kind {
        HookKind::Gate | HookKind::Script | HookKind::Wait | HookKind::Decision => request
            .input
            .workspace
            .as_ref()
            .map(|w| PathBuf::from(&w.path))
            .or_else(|| line_root.map(Path::to_path_buf))
            .unwrap_or_else(|| run_dir.to_path_buf()),
        HookKind::Workspace
        | HookKind::Record
        | HookKind::Integrate
        | HookKind::IntegratePullRequest
        | HookKind::Sync
        | HookKind::Point => line_root
            .map(Path::to_path_buf)
            .or_else(|| {
                request
                    .input
                    .workspace
                    .as_ref()
                    .map(|w| PathBuf::from(&w.path))
            })
            .unwrap_or_else(|| run_dir.to_path_buf()),
    };

    let mut env = BTreeMap::new();
    env.insert(
        RESULT_VAR.to_string(),
        run_dir.join("result.json").to_string_lossy().into_owned(),
    );
    env.insert(
        REPORT_VAR.to_string(),
        run_dir.join("report.jsonl").to_string_lossy().into_owned(),
    );
    env.insert(
        REPORT_OWN_VAR.to_string(),
        run_dir
            .join("report-own.jsonl")
            .to_string_lossy()
            .into_owned(),
    );
    if let Some(data_dir) = pack_data_dir {
        env.insert(
            PACK_DATA_VAR.to_string(),
            data_dir.to_string_lossy().into_owned(),
        );
    }

    let stdin_json =
        serde_json::to_string(&request.input).expect("HookInput is always serializable JSON");
    let timeout = request
        .entry
        .timeout
        .map(|d| Duration::from_secs(d.as_secs()))
        .unwrap_or(TASK_POINT_TIMEOUT);
    let grace = request
        .entry
        .grace
        .map(|d| Duration::from_secs(d.as_secs()))
        .unwrap_or(DEFAULT_GRACE);

    HookCommand {
        argv,
        cwd,
        env,
        stdin_json,
        timeout,
        grace,
        stdout_log: run_dir.join(crate::shim::files::STDOUT_LOG),
        stderr_log: run_dir.join(crate::shim::files::STDERR_LOG),
    }
}

/// Reads the result file at `result_path` (capped so an oversized file cannot OOM) and gives it to
/// [`effective_result`] with the hook's kind and whether it exited zero. The status in the file is the verdict;
/// a child tool's exit code is never forwarded as one.
pub fn read_result(kind: HookKind, exit_zero: bool, result_path: &Path) -> HookResult {
    let Ok(file) = File::open(result_path) else {
        return effective_result(kind, exit_zero, None);
    };
    let mut buf = Vec::new();
    let mut limited = file.take((RESULT_FILE_MAX_BYTES + 1) as u64);
    if let Err(error) = limited.read_to_end(&mut buf) {
        return HookResult {
            status: HookStatus::Error,
            message: format!(
                "could not read result file `{}`: {error}",
                result_path.display()
            ),
            outputs: BTreeMap::new(),
            retry_after: None,
        };
    }
    if buf.len() > RESULT_FILE_MAX_BYTES {
        return HookResult {
            status: HookStatus::Error,
            message: format!(
                "result file `{}` exceeds the {} byte cap",
                result_path.display(),
                RESULT_FILE_MAX_BYTES
            ),
            outputs: BTreeMap::new(),
            retry_after: None,
        };
    }
    effective_result(kind, exit_zero, Some(&buf))
}

impl HookRunner for HookExecutor {
    fn run(&self, request: &HookRequest) -> Result<HookResult, HookRunError> {
        self.run_with_report(request).map(|(result, _)| result)
    }
}

/// Reads both the hook's own primary report file and the shared inherited report file into a [`ReportSummary`].
pub fn collect_reports(own_path: &Path, shared_path: &Path) -> ReportSummary {
    let mut collector = ReportCollector::new(Duration::ZERO);
    for (path, primary) in [(own_path, true), (shared_path, false)] {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        for line in bytes.split(|&b| b == b'\n') {
            if line.is_empty() {
                continue;
            }
            collector.accept_line(Duration::ZERO, line, primary);
        }
    }
    collector.finish()
}

/// Lightweight JSON Schema check for declared hook output schemas (`type`, `enum`, `required`, `properties`).
fn validate_outputs(
    outputs: &BTreeMap<String, Value>,
    schemas: &BTreeMap<String, SchemaObject>,
) -> Result<(), String> {
    for (key, schema_obj) in schemas {
        let Some(value) = outputs.get(key) else {
            continue;
        };
        check_json_value(key, value, &schema_obj.0)?;
    }
    Ok(())
}

fn check_json_value(path: &str, value: &Value, schema: &Value) -> Result<(), String> {
    let Some(obj) = schema.as_object() else {
        return Ok(());
    };
    if let Some(ty) = obj.get("type").and_then(Value::as_str) {
        let ok = match ty {
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "number" => value.is_number(),
            "integer" => value.is_i64() || value.is_u64(),
            "array" => value.is_array(),
            "object" => value.is_object(),
            "null" => value.is_null(),
            _ => true,
        };
        if !ok {
            return Err(format!("`{path}` must be of type `{ty}`"));
        }
    }
    if let Some(allowed) = obj.get("enum").and_then(Value::as_array)
        && !allowed.contains(value)
    {
        return Err(format!("`{path}` is not one of the allowed enum values"));
    }
    if let Some(map) = value.as_object() {
        if let Some(req) = obj.get("required").and_then(Value::as_array) {
            for r in req.iter().filter_map(Value::as_str) {
                if !map.contains_key(r) {
                    return Err(format!("`{path}` is missing required key `{r}`"));
                }
            }
        }
        if let Some(props) = obj.get("properties").and_then(Value::as_object) {
            for (k, prop_schema) in props {
                if let Some(child) = map.get(k) {
                    check_json_value(&format!("{path}.{k}"), child, prop_schema)?;
                }
            }
        }
    }
    Ok(())
}

/// Persisted hook state for a run and its workspace (0.5, State; Stage 7).
///
/// - **Workspace state** merges key by key (`resume` updates one key and leaves the others).
/// - **Run state** keeps every invocation under its hook key (`pack/hook`), returning the latest by default and all on
///   request.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HookStateStore {
    pub workspace: BTreeMap<String, Value>,
    run_history: BTreeMap<String, Vec<BTreeMap<String, Value>>>,
}

impl HookStateStore {
    /// Merges `outputs` key-by-key into workspace state.
    pub fn merge_workspace(&mut self, outputs: &BTreeMap<String, Value>) {
        for (k, v) in outputs {
            self.workspace.insert(k.clone(), v.clone());
        }
    }

    /// Appends one invocation's outputs to run state under `key` (e.g. `pack/hook`).
    pub fn record_run(&mut self, key: impl Into<String>, outputs: BTreeMap<String, Value>) {
        self.run_history
            .entry(key.into())
            .or_default()
            .push(outputs);
    }

    /// Latest outputs recorded for `key`, if any.
    pub fn latest_run(&self, key: &str) -> Option<&BTreeMap<String, Value>> {
        self.run_history.get(key).and_then(|v| v.last())
    }

    /// All invocation outputs recorded for `key`, in invocation order.
    pub fn all_run(&self, key: &str) -> &[BTreeMap<String, Value>] {
        self.run_history.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Builds a flat `state.run` map holding each key's latest outputs for handing to the next hook.
    pub fn run_latest_map(&self) -> BTreeMap<String, Value> {
        self.run_history
            .iter()
            .filter_map(|(k, list)| {
                list.last().map(|latest| {
                    (
                        k.clone(),
                        Value::Object(latest.clone().into_iter().collect()),
                    )
                })
            })
            .collect()
    }
}

/// Runs a chain of point handlers in order (0.5, Chain):
/// - Each handler sees earlier handlers' outputs in `input.state.point`.
/// - A `Refused`, `Fail`, or `Error` verdict stops the chain immediately; later handlers do not run.
pub fn run_point_chain(
    runner: &dyn HookRunner,
    requests: &[HookRequest],
) -> Result<(Vec<HookResult>, BTreeMap<String, Value>), HookRunError> {
    let mut point_state: BTreeMap<String, Value> = BTreeMap::new();
    let mut results = Vec::with_capacity(requests.len());
    for req in requests {
        let mut next = req.clone();
        for (k, v) in &point_state {
            next.input.state.point.insert(k.clone(), v.clone());
        }
        let result = runner.run(&next)?;
        let stop = matches!(
            result.status,
            HookStatus::Refused | HookStatus::Fail | HookStatus::Error | HookStatus::Unverified
        );
        if result.status == HookStatus::Ok {
            for (k, v) in &result.outputs {
                point_state.insert(k.clone(), v.clone());
            }
        }
        results.push(result);
        if stop {
            break;
        }
    }
    Ok((results, point_state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_gets_thirty_seconds_at_a_task_point_and_two_minutes_at_a_move_point() {
        assert_eq!(TASK_POINT_TIMEOUT, Duration::from_secs(30));
        assert_eq!(MOVE_POINT_TIMEOUT, Duration::from_secs(120));
    }

    #[test]
    fn a_stopped_hook_gets_sixty_seconds_unless_its_entry_says_otherwise() {
        assert_eq!(
            HookExecutor::new("/x").default_grace(),
            Duration::from_secs(60)
        );
    }

    #[test]
    fn missing_result_file_becomes_error_even_on_zero_exit() {
        let result = read_result(
            HookKind::Gate,
            true,
            Path::new("/nonexistent/collide-test-result.json"),
        );
        assert_eq!(result.status, HookStatus::Error);
        assert!(result.message.contains("no result file"));
    }

    #[test]
    fn workspace_state_merges_key_by_key_and_run_state_keeps_history() {
        let mut store = HookStateStore::default();
        store.merge_workspace(&BTreeMap::from([
            ("path".into(), Value::String("/wt".into())),
            ("port".into(), Value::from(4000)),
        ]));
        store.merge_workspace(&BTreeMap::from([("port".into(), Value::from(4001))]));
        assert_eq!(store.workspace["path"], Value::String("/wt".into()));
        assert_eq!(store.workspace["port"], Value::from(4001));

        store.record_run(
            "demo/gate",
            BTreeMap::from([("passed".into(), Value::from(10))]),
        );
        store.record_run(
            "demo/gate",
            BTreeMap::from([("passed".into(), Value::from(12))]),
        );
        assert_eq!(store.all_run("demo/gate").len(), 2);
        assert_eq!(
            store.latest_run("demo/gate").unwrap()["passed"],
            Value::from(12)
        );
    }
}
