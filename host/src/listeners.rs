//! The listener check (ts-0208-dx; 0.3, An ACP agent's listener). An ACP agent may open a TCP listener of its own
//! (opencode listens on `127.0.0.1:4096` from its start, ts-0198-tf), so the daemon asks the system which ports the
//! agent's process listens on: once a few seconds after the start, and once at the end. A port found is a record for
//! the Agents page; it is not a refusal.
//!
//! The question is `/usr/sbin/lsof -a -p <pid> -iTCP -sTCP:LISTEN -nP`: the one process, TCP sockets that listen, no
//! name lookups. [`ListenerSource`] is the seam: the daemon runs [`lsof_listeners`], and a test gives a function of its
//! own. [`parse_lsof`] is plain text in, listeners out.

use crate::bounded_run::{cut_message, run_bounded, tail};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

/// `lsof` by its full path, which is not the same on macOS and Linux: the daemon's `PATH` is not the person's.
pub const LSOF: &str = if cfg!(target_os = "linux") {
    "/usr/bin/lsof"
} else {
    "/usr/sbin/lsof"
};

/// How long one `lsof` may run.
const LSOF_WAIT: Duration = Duration::from_secs(10);

/// How long after the start the first check looks ([`ListenerCheck::system`]).
pub const FIRST_CHECK_AFTER: Duration = Duration::from_secs(3);

/// One listening TCP socket of the agent's process: `*` is every address.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Listener {
    pub address: String,
    pub port: u16,
}

/// What finds the listening TCP sockets of a process, by pid. An error is the text of why it could not.
pub type ListenerSource = Arc<dyn Fn(u32) -> Result<Vec<Listener>, String> + Send + Sync>;

/// The seam and its timing, as the daemon lends them to an ask.
#[derive(Clone)]
pub struct ListenerCheck {
    pub source: ListenerSource,
    /// How long after the agent started the first check looks. The second is at the end of the ask.
    pub first_after: Duration,
}

impl ListenerCheck {
    /// The real check: [`lsof_listeners`], first looking [`FIRST_CHECK_AFTER`] after the start.
    pub fn system() -> Self {
        Self {
            #[cfg(unix)]
            source: Arc::new(lsof_listeners),
            #[cfg(windows)]
            source: Arc::new(table_listeners),
            first_after: FIRST_CHECK_AFTER,
        }
    }
}

/// The listening sockets of `pid` in the system's own table: `lsof` is not on Windows.
#[cfg(windows)]
pub fn table_listeners(pid: u32) -> Result<Vec<Listener>, String> {
    let ports = crate::os::system::listening_ports(pid)
        .map_err(|error| format!("the table of listening sockets was not read: {error}"))?;
    let found: BTreeSet<Listener> = ports
        .into_iter()
        .map(|(address, port)| Listener {
            address: match address {
                address if address.is_unspecified() => "*".to_string(),
                std::net::IpAddr::V6(address) => format!("[{address}]"),
                address => address.to_string(),
            },
            port,
        })
        .collect();
    Ok(found.into_iter().collect())
}

/// Runs `lsof` for the process `pid` and reads what it prints. `lsof` exits 1 when it finds nothing to list, so that
/// is "no listener" when it also printed nothing on stderr; any other end is an error with the end of what it said.
pub fn lsof_listeners(pid: u32) -> Result<Vec<Listener>, String> {
    lsof_of(&pid.to_string())
}

/// The ports any of `pids` listens on, asked with one `lsof` where there is one (ts-0564-sb).
pub fn ports_of(pids: &[u32]) -> Result<Vec<u16>, String> {
    #[cfg(windows)]
    let found = {
        let mut all = Vec::new();
        for &pid in pids {
            all.extend(table_listeners(pid)?);
        }
        all
    };
    #[cfg(not(windows))]
    let found = {
        let list: Vec<String> = pids.iter().map(u32::to_string).collect();
        lsof_of(&list.join(","))?
    };
    let ports: BTreeSet<u16> = found.into_iter().map(|each| each.port).collect();
    Ok(ports.into_iter().collect())
}

/// `lsof` for a comma-separated list of process ids.
fn lsof_of(pids: &str) -> Result<Vec<Listener>, String> {
    let mut command = Command::new(LSOF);
    command
        .args(["-a", "-p", pids, "-iTCP", "-sTCP:LISTEN", "-nP"])
        .env_clear();
    let captured = run_bounded(command, None, LSOF_WAIT)
        .map_err(|error| format!("{LSOF} did not run: {error}"))?;
    if captured.stdout_cut {
        return Err(cut_message("stdout"));
    }
    match captured.code {
        Some(0) => Ok(parse_lsof(&String::from_utf8_lossy(&captured.stdout))),
        Some(1) if captured.stdout.is_empty() && captured.stderr.is_empty() => Ok(Vec::new()),
        Some(1) if !captured.stdout.is_empty() => {
            Ok(parse_lsof(&String::from_utf8_lossy(&captured.stdout)))
        }
        code => Err(format!(
            "{LSOF} ended with {}: {}",
            code.map_or_else(|| "a signal".to_string(), |code| format!("code {code}")),
            tail(&captured.stderr)
        )),
    }
}

/// The listening sockets in `lsof`'s output, each once, in order. Only a line that ends `(LISTEN)` and whose name is
/// `address:port` with a port that fits is read: the header, a warning and anything else are not sockets.
pub fn parse_lsof(output: &str) -> Vec<Listener> {
    let mut found = BTreeSet::new();
    for line in output.lines() {
        let Some(rest) = line.trim_end().strip_suffix("(LISTEN)") else {
            continue;
        };
        let Some(name) = rest.split_whitespace().last() else {
            continue;
        };
        let Some((address, port)) = name.rsplit_once(':') else {
            continue;
        };
        let (Ok(port), address) = (
            port.parse::<u16>(),
            address.trim_start_matches('[').trim_end_matches(']'),
        ) else {
            continue;
        };
        if !address.is_empty() {
            found.insert(Listener {
                address: address.to_string(),
                port,
            });
        }
    }
    found.into_iter().collect()
}

/// What an ask keeps of its checks: each one, in order, and every port any of them found. This is the `listeners` of the
/// ask's record, for the Agents page:
///
/// ```json
/// { "checks": [ { "when": "after_start", "found": [ { "address": "127.0.0.1", "port": 4096 } ], "problem": null },
///               { "when": "at_end", "found": [], "problem": "..." } ],
///   "found": [ { "address": "127.0.0.1", "port": 4096 } ] }
/// ```
///
/// `problem` is the text of why a check did not look (`lsof` failed, or the agent had ended), and `found` of such a
/// check is empty: a check that did not look is not a check that found nothing.
#[derive(Debug, Default)]
pub struct ListenerLog {
    checks: Vec<Value>,
    found: BTreeSet<Listener>,
}

/// When a check looked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    AfterStart,
    AtEnd,
}

impl When {
    fn word(self) -> &'static str {
        match self {
            When::AfterStart => "after_start",
            When::AtEnd => "at_end",
        }
    }
}

impl ListenerLog {
    /// Notes what a check found, or why it did not look.
    pub fn record(&mut self, when: When, result: Result<Vec<Listener>, String>) {
        let (found, problem) = match result {
            Ok(found) => (found, None),
            Err(problem) => (Vec::new(), Some(problem)),
        };
        self.checks.push(json!({
            "when": when.word(),
            "found": found.iter().map(listener_json).collect::<Vec<_>>(),
            "problem": problem,
        }));
        self.found.extend(found);
    }

    pub fn to_json(&self) -> Value {
        json!({
            "checks": self.checks,
            "found": self.found.iter().map(listener_json).collect::<Vec<_>>(),
        })
    }
}

fn listener_json(listener: &Listener) -> Value {
    json!({ "address": listener.address, "port": listener.port })
}
