//! Per-run loopback HTTP/CONNECT egress proxy for Stage 3f whole-process containment (Stage 3f, "The egress proxy").
//!
//! Runs synchronously on `std::net::TcpListener` (`127.0.0.1:0`), with no external HTTP crate and no TLS termination:
//! - Handles `CONNECT host:port` tunnels and plain HTTP requests (`GET http://host/...`).
//! - Refuses IP literals and loopback targets by default (tests may opt in to local fake upstreams via
//!   [`EgressPolicy::local_target_override`]).
//! - Checks the target host against a dynamic allowlist (`allowed_hosts`, updatable at runtime via
//!   [`EgressProxy::allow_host`] / [`EgressProxy::revoke_host`]).
//! - On `CONNECT`, inspects the initial TLS `ClientHello` SNI extension before forwarding bytes and closes the tunnel
//!   immediately when the SNI host differs from the requested `CONNECT` host.
//! - Records every [`EgressDecision`] in memory and optionally appends JSONL lines to `log_path` so denials made
//!   while the daemon is down survive for later recording.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const HEADER_MAX_BYTES: usize = 64 * 1024;
const CLIENT_HELLO_PEEK_BYTES: usize = 16 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Why an egress connection was allowed or refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum EgressOutcome {
    Allowed,
    Denied { reason: String },
    DaemonDown { reason: String },
    SniMismatch { sni: String },
    UpstreamError { message: String },
}

/// One recorded egress connection attempt, suitable for in-memory inspection and JSONL persistence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EgressDecision {
    pub unix_ms: u64,
    pub method: String,
    pub host: String,
    pub port: u16,
    #[serde(flatten)]
    pub outcome: EgressOutcome,
}

/// Dynamic policy decision returned by an optional host-ask hook when a host is not on the static allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostDecision {
    Allow,
    Deny(String),
    DaemonDown,
}

/// Callback invoked for an unlisted host (e.g., to ask a present person or check daemon presence).
pub type HostDecider = Arc<dyn Fn(&str, u16) -> HostDecision + Send + Sync>;

/// Static and runtime configuration for an [`EgressProxy`].
#[derive(Clone, Default)]
pub struct EgressConfig {
    /// Allowed hostnames (lowercased; exact match).
    pub allowed_hosts: Vec<String>,
    /// Optional upstream HTTP CONNECT proxy (`host:port`), derived from the person's own `HTTPS_PROXY`.
    pub upstream_proxy: Option<String>,
    /// Optional JSONL file path where each [`EgressDecision`] is appended atomically per line.
    pub log_path: Option<PathBuf>,
    /// Optional dynamic decider for hosts not on `allowed_hosts`. When `None`, unlisted hosts are refused immediately.
    pub decider: Option<HostDecider>,
    /// Test-only: map specific allowed hostnames to a local `SocketAddr` so integration tests can verify end-to-end
    /// CONNECT/SNI/HTTP proxying against local fake servers without public internet access.
    pub test_target_map: BTreeMap<String, SocketAddr>,
}

struct SharedState {
    allowed: RwLock<BTreeSet<String>>,
    upstream_proxy: Option<String>,
    log_path: Option<PathBuf>,
    decider: Option<HostDecider>,
    test_target_map: BTreeMap<String, SocketAddr>,
    decisions: Mutex<Vec<EgressDecision>>,
    log_lock: Mutex<()>,
}

impl SharedState {
    fn record(&self, method: &str, host: &str, port: u16, outcome: EgressOutcome) {
        let unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let decision = EgressDecision {
            unix_ms,
            method: method.to_string(),
            host: host.to_string(),
            port,
            outcome,
        };
        if let Some(path) = &self.log_path
            && let Ok(_guard) = self.log_lock.lock()
            && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
            && let Ok(line) = serde_json::to_string(&decision)
        {
            let _ = writeln!(file, "{line}");
        }
        if let Ok(mut list) = self.decisions.lock() {
            list.push(decision);
        }
    }

    fn check_host(&self, host: &str, port: u16) -> Result<(), (u16, String, EgressOutcome)> {
        let lower = normalize_host(host);
        if lower.is_empty() {
            let reason = "missing host name".to_string();
            return Err((400, reason.clone(), EgressOutcome::Denied { reason }));
        }
        if is_ip_literal(&lower) {
            let reason = format!(
                "host '{lower}' is an IP literal; Collide's egress proxy refuses direct IP targets"
            );
            return Err((403, reason.clone(), EgressOutcome::Denied { reason }));
        }
        if is_loopback_name(&lower) {
            let reason = format!(
                "host '{lower}' is a loopback target; Collide's egress proxy refuses loopback targets"
            );
            return Err((403, reason.clone(), EgressOutcome::Denied { reason }));
        }
        let is_allowed = self
            .allowed
            .read()
            .map(|set| set.contains(&lower))
            .unwrap_or(false);
        if is_allowed {
            return Ok(());
        }
        if let Some(decider) = &self.decider {
            match decider(&lower, port) {
                HostDecision::Allow => {
                    if let Ok(mut set) = self.allowed.write() {
                        set.insert(lower);
                    }
                    return Ok(());
                }
                HostDecision::Deny(reason) => {
                    let body = format!("host '{lower}' refused: {reason}");
                    return Err((403, body.clone(), EgressOutcome::Denied { reason: body }));
                }
                HostDecision::DaemonDown => {
                    let body = format!(
                        "host '{lower}' is not on this run's allowlist, and Collide is not answering"
                    );
                    return Err((
                        403,
                        body.clone(),
                        EgressOutcome::DaemonDown { reason: body },
                    ));
                }
            }
        }
        let body = format!("host '{lower}' is not on this run's allowlist (rule: run.hosts)");
        Err((403, body.clone(), EgressOutcome::Denied { reason: body }))
    }

    fn connect_upstream(&self, host: &str, port: u16) -> io::Result<TcpStream> {
        let lower = normalize_host(host);
        if let Some(mapped) = self.test_target_map.get(&lower) {
            return TcpStream::connect_timeout(mapped, CONNECT_TIMEOUT);
        }
        if let Some(upstream) = &self.upstream_proxy {
            return connect_via_upstream(upstream, &lower, port);
        }
        let addr = (lower.as_str(), port)
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::AddrNotAvailable, "no resolved address")
            })?;
        // Also prevent DNS rebinding to loopback or unspecified addresses.
        if addr.ip().is_loopback() || addr.ip().is_unspecified() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                LoopbackRefusal(format!(
                    "'{lower}' resolved to loopback/unspecified address {}",
                    addr.ip()
                )),
            ));
        }
        TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
    }
}

/// The proxy's own refusal of a resolved address. Its type tells it apart from the operating system's
/// `PermissionDenied` of a connect, which has the same error kind.
#[derive(Debug)]
struct LoopbackRefusal(String);

impl std::fmt::Display for LoopbackRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LoopbackRefusal {}

/// What to record for a failed `connect_upstream`: a denial when the proxy refused, else a failed connection.
fn connect_failure(error: &io::Error, message: &str) -> EgressOutcome {
    let message = message.to_string();
    if error.get_ref().is_some_and(|e| e.is::<LoopbackRefusal>()) {
        EgressOutcome::Denied { reason: message }
    } else {
        EgressOutcome::UpstreamError { message }
    }
}

/// A running per-run egress proxy bound on `127.0.0.1:<port>`.
pub struct EgressProxy {
    addr: SocketAddr,
    state: Arc<SharedState>,
    stop: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
}

impl EgressProxy {
    /// Starts the proxy on an ephemeral loopback port (`127.0.0.1:0`).
    pub fn start(config: EgressConfig) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let allowed: BTreeSet<String> = config
            .allowed_hosts
            .into_iter()
            .map(|h| normalize_host(&h))
            .filter(|h| !h.is_empty())
            .collect();
        let state = Arc::new(SharedState {
            allowed: RwLock::new(allowed),
            upstream_proxy: config.upstream_proxy,
            log_path: config.log_path,
            decider: config.decider,
            test_target_map: config
                .test_target_map
                .into_iter()
                .map(|(k, v)| (normalize_host(&k), v))
                .collect(),
            decisions: Mutex::new(Vec::new()),
            log_lock: Mutex::new(()),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let accept_state = Arc::clone(&state);
        let accept_stop = Arc::clone(&stop);
        let accept_thread = thread::Builder::new()
            .name(format!("collide-egress-{}", addr.port()))
            .spawn(move || {
                while !accept_stop.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let conn_state = Arc::clone(&accept_state);
                            let _ = thread::Builder::new()
                                .name("collide-egress-conn".into())
                                .spawn(move || {
                                    handle_connection(stream, &conn_state);
                                });
                        }
                        Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => {
                            thread::sleep(Duration::from_millis(10));
                        }
                    }
                }
            })?;
        Ok(Self {
            addr,
            state,
            stop,
            accept_thread: Some(accept_thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Environment variables to inject into a contained child so HTTP/HTTPS tools route through this proxy.
    pub fn proxy_env(&self) -> BTreeMap<String, String> {
        let url = format!("http://127.0.0.1:{}", self.port());
        let no_proxy = "localhost,127.0.0.1,::1".to_string();
        BTreeMap::from([
            ("HTTP_PROXY".to_string(), url.clone()),
            ("HTTPS_PROXY".to_string(), url.clone()),
            ("ALL_PROXY".to_string(), url.clone()),
            ("http_proxy".to_string(), url.clone()),
            ("https_proxy".to_string(), url),
            ("NO_PROXY".to_string(), no_proxy.clone()),
            ("no_proxy".to_string(), no_proxy),
            ("NODE_USE_ENV_PROXY".to_string(), "1".to_string()),
        ])
    }

    /// Adds a host to this running proxy's allowlist (e.g. after the user picks "Allow for this run").
    pub fn allow_host(&self, host: &str) {
        let lower = normalize_host(host);
        if !lower.is_empty()
            && let Ok(mut set) = self.state.allowed.write()
        {
            set.insert(lower);
        }
    }

    /// Removes a host from this running proxy's allowlist.
    pub fn revoke_host(&self, host: &str) {
        let lower = normalize_host(host);
        if let Ok(mut set) = self.state.allowed.write() {
            set.remove(&lower);
        }
    }

    /// Snapshot of every recorded egress decision so far.
    pub fn decisions(&self) -> Vec<EgressDecision> {
        self.state
            .decisions
            .lock()
            .map(|list| list.clone())
            .unwrap_or_default()
    }

    /// Stops accepting new connections and joins the accept thread.
    pub fn shutdown(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.accept_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for EgressProxy {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

fn handle_connection(mut client: TcpStream, state: &SharedState) {
    let _ = client.set_read_timeout(Some(READ_TIMEOUT));
    let _ = client.set_write_timeout(Some(READ_TIMEOUT));

    let Ok(header_bytes) = read_http_head(&mut client) else {
        return;
    };
    if header_bytes.is_empty() {
        return;
    }
    let head = String::from_utf8_lossy(&header_bytes);
    let mut lines = head.split("\r\n");
    let Some(request_line) = lines.next() else {
        let _ = write_error_response(&mut client, 400, "empty HTTP request");
        return;
    };
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 3 {
        let _ = write_error_response(&mut client, 400, "malformed HTTP request line");
        return;
    }
    let method = parts[0];
    let target = parts[1];
    let version = parts[2];

    if method.eq_ignore_ascii_case("CONNECT") {
        let Some((host, port)) = parse_authority(target, 443) else {
            let _ = write_error_response(&mut client, 400, "malformed CONNECT authority");
            return;
        };
        if let Err((status, body, outcome)) = state.check_host(&host, port) {
            state.record("CONNECT", &host, port, outcome);
            let _ = write_error_response(&mut client, status, &body);
            return;
        }
        if client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .is_err()
        {
            return;
        }
        // Inspect initial client bytes for TLS ClientHello SNI *before* dialing upstream so an SNI-spoofing
        // client never even opens a socket to the target host.
        let mut first = vec![0u8; CLIENT_HELLO_PEEK_BYTES];
        let n = match client.read(&mut first) {
            Ok(0) => {
                state.record("CONNECT", &host, port, EgressOutcome::Allowed);
                return;
            }
            Ok(n) => n,
            Err(_) => return,
        };
        first.truncate(n);
        if let Some(sni) = extract_tls_sni(&first)
            && !sni.eq_ignore_ascii_case(&host)
        {
            state.record("CONNECT", &host, port, EgressOutcome::SniMismatch { sni });
            return;
        }
        let mut upstream = match state.connect_upstream(&host, port) {
            Ok(stream) => stream,
            Err(error) => {
                let message = format!("could not connect to {host}:{port}: {error}");
                state.record("CONNECT", &host, port, connect_failure(&error, &message));
                return;
            }
        };
        state.record("CONNECT", &host, port, EgressOutcome::Allowed);
        if upstream.write_all(&first).is_err() {
            return;
        }
        relay_bidirectional(client, upstream);
        return;
    }

    // Plain HTTP proxy request: `GET http://host[:port]/path HTTP/1.1`
    let Some((host, port, origin_path)) = parse_http_target(target, &head) else {
        let _ = write_error_response(&mut client, 400, "could not determine HTTP target host");
        return;
    };
    if let Err((status, body, outcome)) = state.check_host(&host, port) {
        state.record(method, &host, port, outcome);
        let _ = write_error_response(&mut client, status, &body);
        return;
    }
    let mut upstream = match state.connect_upstream(&host, port) {
        Ok(stream) => stream,
        Err(error) => {
            let message = format!("could not connect to {host}:{port}: {error}");
            state.record(method, &host, port, connect_failure(&error, &message));
            let _ = write_error_response(&mut client, 502, &message);
            return;
        }
    };
    state.record(method, &host, port, EgressOutcome::Allowed);

    // Rewrite request line to origin-form and strip hop-by-hop Proxy-* headers.
    let mut rewritten = format!("{method} {origin_path} {version}\r\n");
    let mut has_host = false;
    for line in head.split("\r\n").skip(1) {
        if line.is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("proxy-connection:") || lower.starts_with("proxy-authorization:") {
            continue;
        }
        if lower.starts_with("host:") {
            has_host = true;
        }
        rewritten.push_str(line);
        rewritten.push_str("\r\n");
    }
    if !has_host {
        rewritten.push_str(&format!("Host: {host}\r\n"));
    }
    rewritten.push_str("Connection: close\r\n\r\n");
    if upstream.write_all(rewritten.as_bytes()).is_err() {
        return;
    }
    relay_bidirectional(client, upstream);
}

fn read_http_head(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(512);
    let mut byte = [0u8; 1];
    while buf.len() < HEADER_MAX_BYTES {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                buf.push(byte[0]);
                if buf.ends_with(b"\r\n\r\n") {
                    break;
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(buf)
}

fn write_error_response(stream: &mut TcpStream, status: u16, body: &str) -> io::Result<()> {
    let reason = match status {
        400 => "Bad Request",
        403 => "Forbidden",
        502 => "Bad Gateway",
        _ => "Error",
    };
    let body_line = format!("{body}\n");
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_line}",
        body_line.len()
    );
    stream.write_all(response.as_bytes())
}

fn connect_via_upstream(upstream: &str, host: &str, port: u16) -> io::Result<TcpStream> {
    let stripped = upstream
        .strip_prefix("http://")
        .or_else(|| upstream.strip_prefix("https://"))
        .unwrap_or(upstream)
        .trim_end_matches('/');
    let mut stream = TcpStream::connect(stripped)?;
    let req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
    stream.write_all(req.as_bytes())?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut status_line = String::new();
    reader.read_line(&mut status_line)?;
    if !status_line.contains(" 200 ") {
        return Err(io::Error::other(format!(
            "upstream proxy refused CONNECT: {}",
            status_line.trim()
        )));
    }
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
    }
    Ok(stream)
}

fn relay_bidirectional(client: TcpStream, upstream: TcpStream) {
    let _ = client.set_read_timeout(None);
    let _ = client.set_write_timeout(None);
    let _ = upstream.set_read_timeout(None);
    let _ = upstream.set_write_timeout(None);

    let Ok(mut c_read) = client.try_clone() else {
        return;
    };
    let Ok(mut u_write) = upstream.try_clone() else {
        return;
    };
    let forward = thread::spawn(move || {
        let _ = io::copy(&mut c_read, &mut u_write);
        let _ = u_write.shutdown(std::net::Shutdown::Write);
    });
    let mut u_read = upstream;
    let mut c_write = client;
    let _ = io::copy(&mut u_read, &mut c_write);
    let _ = c_write.shutdown(std::net::Shutdown::Write);
    let _ = forward.join();
}

/// Normalizes a host string: trims whitespace, strips brackets around IPv6, strips trailing dot, lowercases.
pub fn normalize_host(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Whether `host` is an IPv4 or IPv6 literal (including bracketed IPv6).
pub fn is_ip_literal(host: &str) -> bool {
    let clean = normalize_host(host);
    clean.parse::<IpAddr>().is_ok()
}

/// Whether `host` names loopback (`localhost`, `*.localhost`, or a loopback IP).
pub fn is_loopback_name(host: &str) -> bool {
    let clean = normalize_host(host);
    clean == "localhost"
        || clean.ends_with(".localhost")
        || clean
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

fn parse_authority(authority: &str, default_port: u16) -> Option<(String, u16)> {
    let authority = authority.trim();
    if authority.starts_with('[') {
        let end = authority.find(']')?;
        let host = &authority[1..end];
        let rest = &authority[end + 1..];
        let port = if let Some(p) = rest.strip_prefix(':') {
            p.parse::<u16>().ok()?
        } else if rest.is_empty() {
            default_port
        } else {
            return None;
        };
        return Some((normalize_host(host), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port_str)) => {
            let port = port_str.parse::<u16>().ok()?;
            Some((normalize_host(host), port))
        }
        None => Some((normalize_host(authority), default_port)),
    }
}

fn parse_http_target(target: &str, head: &str) -> Option<(String, u16, String)> {
    if let Some(rest) = target.strip_prefix("http://") {
        let (authority, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let (host, port) = parse_authority(authority, 80)?;
        return Some((host, port, path.to_string()));
    }
    // Origin-form request: look up Host header.
    for line in head.split("\r\n").skip(1) {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("host")
        {
            let (host, port) = parse_authority(v.trim(), 80)?;
            return Some((host, port, target.to_string()));
        }
    }
    None
}

/// Extracts the TLS Server Name Indication (`host_name`, extension `0x0000`) from a TLS `ClientHello` record.
/// Returns `None` if `bytes` is not a TLS ClientHello or carries no SNI extension.
pub fn extract_tls_sni(bytes: &[u8]) -> Option<String> {
    // TLS record header: type=0x16 (Handshake), version (2 bytes), length (2 bytes).
    if bytes.len() < 5 || bytes[0] != 0x16 {
        return None;
    }
    let record_len = u16::from_be_bytes([bytes[3], bytes[4]]) as usize;
    let payload = bytes.get(5..5 + record_len.min(bytes.len() - 5))?;

    // Handshake header: msg_type=0x01 (ClientHello), length (3 bytes).
    if payload.len() < 4 || payload[0] != 0x01 {
        return None;
    }
    let mut i = 4usize;
    // client_version (2) + random (32)
    i = i.checked_add(34)?;
    // session_id
    let session_id_len = *payload.get(i)? as usize;
    i = i.checked_add(1 + session_id_len)?;
    // cipher_suites
    let cs_len = u16::from_be_bytes([*payload.get(i)?, *payload.get(i + 1)?]) as usize;
    i = i.checked_add(2 + cs_len)?;
    // compression_methods
    let cm_len = *payload.get(i)? as usize;
    i = i.checked_add(1 + cm_len)?;
    // extensions_length
    let ext_total = u16::from_be_bytes([*payload.get(i)?, *payload.get(i + 1)?]) as usize;
    i = i.checked_add(2)?;
    let ext_end = (i + ext_total).min(payload.len());

    while i + 4 <= ext_end {
        let ext_type = u16::from_be_bytes([payload[i], payload[i + 1]]);
        let ext_len = u16::from_be_bytes([payload[i + 2], payload[i + 3]]) as usize;
        i += 4;
        if i + ext_len > ext_end {
            break;
        }
        if ext_type == 0x0000 {
            // server_name_list: 2-byte list length, then entries (1-byte type, 2-byte len, bytes).
            let ext = &payload[i..i + ext_len];
            if ext.len() < 2 {
                return None;
            }
            let mut j = 2usize;
            while j + 3 <= ext.len() {
                let name_type = ext[j];
                let name_len = u16::from_be_bytes([ext[j + 1], ext[j + 2]]) as usize;
                j += 3;
                if j + name_len > ext.len() {
                    break;
                }
                if name_type == 0x00 {
                    return std::str::from_utf8(&ext[j..j + name_len])
                        .ok()
                        .map(normalize_host);
                }
                j += name_len;
            }
        }
        i += ext_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal valid TLS ClientHello record containing a single SNI extension for `hostname`.
    pub(crate) fn fake_client_hello(hostname: &str) -> Vec<u8> {
        let name_bytes = hostname.as_bytes();
        // SNI extension body: list_len (2) + name_type (1) + name_len (2) + name
        let list_len = (1 + 2 + name_bytes.len()) as u16;
        let mut sni_ext = Vec::new();
        sni_ext.extend_from_slice(&0x0000u16.to_be_bytes());
        sni_ext.extend_from_slice(&(2 + list_len).to_be_bytes());
        sni_ext.extend_from_slice(&list_len.to_be_bytes());
        sni_ext.push(0x00);
        sni_ext.extend_from_slice(&(name_bytes.len() as u16).to_be_bytes());
        sni_ext.extend_from_slice(name_bytes);

        let mut hello_body = Vec::new();
        hello_body.extend_from_slice(&[0x03, 0x03]); // TLS 1.2
        hello_body.extend_from_slice(&[0u8; 32]); // random
        hello_body.push(0); // session_id len
        hello_body.extend_from_slice(&2u16.to_be_bytes()); // cipher_suites len
        hello_body.extend_from_slice(&[0x13, 0x01]); // TLS_AES_128_GCM_SHA256
        hello_body.push(1); // compression len
        hello_body.push(0); // null compression
        hello_body.extend_from_slice(&(sni_ext.len() as u16).to_be_bytes());
        hello_body.extend_from_slice(&sni_ext);

        let hs_len = hello_body.len();
        let mut handshake = vec![
            0x01, // ClientHello
            ((hs_len >> 16) & 0xff) as u8,
            ((hs_len >> 8) & 0xff) as u8,
            (hs_len & 0xff) as u8,
        ];
        handshake.extend_from_slice(&hello_body);

        let mut record = Vec::new();
        record.push(0x16); // Handshake record
        record.extend_from_slice(&[0x03, 0x01]);
        record.extend_from_slice(&(handshake.len() as u16).to_be_bytes());
        record.extend_from_slice(&handshake);
        record
    }

    #[test]
    fn extracts_sni_from_tls_client_hello() {
        let hello = fake_client_hello("Crates.IO");
        assert_eq!(extract_tls_sni(&hello).as_deref(), Some("crates.io"));
        assert_eq!(extract_tls_sni(b"GET / HTTP/1.1\r\n\r\n"), None);
    }

    #[test]
    fn rejects_ip_literals_and_loopback_names() {
        assert!(is_ip_literal("1.1.1.1"));
        assert!(is_ip_literal("[::1]"));
        assert!(!is_ip_literal("crates.io"));
        assert!(is_loopback_name("localhost"));
        assert!(is_loopback_name("sub.localhost."));
        assert!(is_loopback_name("127.0.0.1"));
        assert!(!is_loopback_name("registry.npmjs.org"));
    }

    #[test]
    fn host_check_enforces_allowlist_ip_loopback_and_daemon_down() {
        let state = SharedState {
            allowed: RwLock::new(BTreeSet::from(["crates.io".to_string()])),
            upstream_proxy: None,
            log_path: None,
            decider: Some(Arc::new(|host, _| {
                if host == "pending.example" {
                    HostDecision::DaemonDown
                } else {
                    HostDecision::Deny("not allowed".to_string())
                }
            })),
            test_target_map: BTreeMap::new(),
            decisions: Mutex::new(Vec::new()),
            log_lock: Mutex::new(()),
        };
        assert!(state.check_host("crates.io", 443).is_ok());
        assert!(state.check_host("CRATES.IO.", 443).is_ok());
        assert!(matches!(
            state.check_host("93.184.216.34", 443),
            Err((403, _, EgressOutcome::Denied { .. }))
        ));
        assert!(matches!(
            state.check_host("localhost", 8080),
            Err((403, _, EgressOutcome::Denied { .. }))
        ));
        assert!(matches!(
            state.check_host("evil.example", 443),
            Err((403, _, EgressOutcome::Denied { .. }))
        ));
        assert!(matches!(
            state.check_host("pending.example", 443),
            Err((403, _, EgressOutcome::DaemonDown { .. }))
        ));
    }

    #[test]
    fn records_its_loopback_refusal_as_a_denial_for_both_request_kinds() {
        // `127.1` is no IP literal to the name checks, and resolves to loopback without DNS.
        let proxy = EgressProxy::start(EgressConfig {
            allowed_hosts: vec!["127.1".into()],
            upstream_proxy: None,
            log_path: None,
            decider: None,
            test_target_map: BTreeMap::new(),
        })
        .unwrap();
        for request in [
            "CONNECT 127.1:443 HTTP/1.1\r\n\r\n",
            "GET http://127.1/ HTTP/1.1\r\nHost: 127.1\r\n\r\n",
        ] {
            let mut client = TcpStream::connect(proxy.addr()).unwrap();
            client.write_all(request.as_bytes()).unwrap();
            if request.starts_with("CONNECT") {
                // The tunnel is answered first; the upstream is dialled after the client's first bytes.
                let mut answer = [0u8; 256];
                assert!(client.read(&mut answer).unwrap() > 0);
                client.write_all(b"hello").unwrap();
            }
            let mut rest = Vec::new();
            let _ = client.read_to_end(&mut rest);
        }
        let decisions = proxy.decisions();
        assert_eq!(decisions.len(), 2);
        for decision in decisions {
            assert!(
                matches!(&decision.outcome, EgressOutcome::Denied { reason } if reason.contains("loopback")),
                "{decision:?}"
            );
        }
    }

    #[test]
    fn records_the_systems_permission_error_as_a_failed_connection() {
        let error = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(matches!(
            connect_failure(&error, "could not connect"),
            EgressOutcome::UpstreamError { .. }
        ));
    }
}
