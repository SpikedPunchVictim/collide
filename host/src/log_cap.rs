//! The daemon's log, with a size cap and one rotated file (ts-0056 decision 8; 0.2, Durability). [`CappedLog`] appends
//! to `daemon.log`; when a write would take the file over the cap, `daemon.log` is renamed to `daemon.log.1`, which
//! replaces the rotated file that was there, and a new `daemon.log` is started. So the log never holds more than twice
//! the cap on disk, and the latest lines are always in `daemon.log` or, just after a rotation, in `daemon.log.1`.
//!
//! The daemon's standard error also goes to `daemon.log` when a launch redirects it (a panic message, a line before the
//! log is open). A descriptor keeps the file it was given, so after one rotation it would write to `daemon.log.1`, and
//! after the second to a file nobody can reach. So [`CappedLog::open_following`] takes a descriptor to follow: after
//! each rotation the new `daemon.log` is `dup2`'d onto it, and those lines stay in the current log. The daemon's binary
//! passes descriptor 2 only when [`fd_is_file`] says it is `daemon.log` (a daemon started by hand, with standard error
//! on a terminal, is left alone).
//!
//! A single write over the cap is cut to the cap, so a line cannot take the file past it.

pub use crate::os::fs::fd_is_file;
use crate::os::fs::{OpenOptionsExt, RawFd, redirect_fd};
use collide_core::env_scrub::is_secret_shaped;
use collide_core::owner::{DaemonLogParams, DaemonLogResult};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The cap of `daemon.log`, in bytes. The plan sets none: ten megabytes is some tens of thousands of lines, enough to
/// show a day of a busy daemon, and the two files together are a small part of a disk.
pub const DEFAULT_LOG_CAP_BYTES: u64 = 10 * 1024 * 1024;

/// Default number of lines returned by [`read_daemon_log`].
pub const DEFAULT_TAIL_LINES: u32 = 200;
/// Maximum number of lines a single [`read_daemon_log`] call may return.
pub const MAX_TAIL_LINES: u32 = 1000;
/// Maximum number of bytes read from `daemon.log` in one [`read_daemon_log`] call.
pub const MAX_READ_BYTES: u64 = 256 * 1024;
/// Maximum number of bytes kept from one line before appending an explicit cut notice.
pub const MAX_LINE_BYTES: usize = 4096;
/// Placeholder written in place of every secret-shaped value.
pub const REDACTED_VALUE: &str = "[redacted]";

/// A log file that rotates once at a size cap.
pub struct CappedLog {
    path: PathBuf,
    rotated: PathBuf,
    cap: u64,
    file: File,
    size: u64,
    follow: Option<RawFd>,
}

impl CappedLog {
    /// Opens `path` for appending (making it, mode `0600`, when it is not there). `cap` is at least one byte.
    pub fn open(path: &Path, cap: u64) -> io::Result<CappedLog> {
        CappedLog::open_following(path, cap, None)
    }

    /// As [`CappedLog::open`], and `follow` is a descriptor that is writing to `path` now (the daemon's standard
    /// error): after each rotation the new file is `dup2`'d onto it.
    pub fn open_following(path: &Path, cap: u64, follow: Option<RawFd>) -> io::Result<CappedLog> {
        let file = open_append(path)?;
        let size = file.metadata()?.len();
        let mut rotated = path.as_os_str().to_owned();
        rotated.push(".1");
        Ok(CappedLog {
            path: path.to_path_buf(),
            rotated: PathBuf::from(rotated),
            cap: cap.max(1),
            file,
            size,
            follow,
        })
    }

    fn rotate(&mut self) -> io::Result<()> {
        crate::os::fs::rename(&self.path, &self.rotated)?;
        self.file = open_append(&self.path)?;
        self.size = 0;
        if let Some(fd) = self.follow {
            redirect_fd(&self.file, fd)?;
        }
        Ok(())
    }
}

fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
}

impl Write for CappedLog {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let keep = &buf[..buf.len().min(self.cap as usize)];
        if self.size > 0 && self.size + keep.len() as u64 > self.cap {
            self.rotate()?;
        }
        self.file.write_all(keep)?;
        self.size += keep.len() as u64;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Maximum integer preserved losslessly across JSON and JavaScript IEEE-754 doubles (`2^53 - 1`).
const MAX_SAFE_JS_INT: u64 = (1u64 << 53) - 1;

/// Folds a 64-bit `(dev, ino)` identity into 53 bits so `generation` round-trips losslessly through JS `number`.
fn file_generation_from_ids(dev: u64, ino: u64) -> u64 {
    let mixed = dev.rotate_left(32) ^ ino;
    (mixed ^ (mixed >> 53)) & MAX_SAFE_JS_INT
}

/// Stable file identity across reads; changes when `daemon.log` is rotated or replaced.
fn file_generation(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        file_generation_from_ids(meta.dev(), meta.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0
    }
}

fn rotated_path(path: &Path) -> PathBuf {
    let mut rotated = path.as_os_str().to_owned();
    rotated.push(".1");
    PathBuf::from(rotated)
}

/// Whether a key name in a `key=value`, `key: value`, or `"key": "value"` pair may hold a secret.
fn is_secret_key(raw: &str) -> bool {
    let normalized = raw.trim().replace('-', "_").to_ascii_uppercase();
    if normalized.is_empty() {
        return false;
    }
    is_secret_shaped(&normalized)
        || matches!(
            normalized.as_str(),
            "AUTHORIZATION"
                | "COOKIE"
                | "SET_COOKIE"
                | "PASSWD"
                | "PWD"
                | "PASSPHRASE"
                | "CREDENTIAL"
                | "WEBHOOK"
                | "DSN"
                | "PRIVATE_KEY"
                | "APIKEY"
                | "SESSION_ID"
                | "X_API_KEY"
                | "X_AUTH_TOKEN"
        )
        || normalized.ends_with("_AUTH")
        || normalized.ends_with("_PASS")
        || normalized.ends_with("_PWD")
        || normalized.ends_with("_PASSWD")
        || normalized.ends_with("_APIKEY")
        || normalized.ends_with("_DSN")
        || normalized.ends_with("_WEBHOOK")
        || normalized.ends_with("_COOKIE")
        || normalized.ends_with("_CREDENTIAL")
}

fn is_cookie_key(raw: &str) -> bool {
    let normalized = raw.trim().replace('-', "_").to_ascii_uppercase();
    matches!(normalized.as_str(), "COOKIE" | "SET_COOKIE")
}

fn is_key_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

fn is_value_stop(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b',' | b';' | b'&' | b'}' | b']' | b')' | b'"' | b'\'' | b'>'
        )
}

fn is_cookie_value_stop(b: u8) -> bool {
    matches!(b, b'}' | b']' | b')' | b'"' | b'\'' | b'>' | b'\r' | b'\n')
}

/// Redacts `scheme://user:pass@host` userinfo inside a line.
fn redact_url_userinfo(line: &str) -> (String, u64) {
    let mut out = String::with_capacity(line.len());
    let mut count = 0u64;
    let mut rest = line;
    while let Some(scheme_pos) = rest.find("://") {
        let after_start = scheme_pos + 3;
        out.push_str(&rest[..after_start]);
        let after = &rest[after_start..];
        let auth_end = after
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\'' | ',' | ';' | ')' | ']' | '}')
            })
            .unwrap_or(after.len());
        let authority = &after[..auth_end];
        if let Some(at) = authority.rfind('@') {
            let userinfo = &authority[..at];
            if userinfo == REDACTED_VALUE {
                out.push_str(authority);
            } else {
                out.push_str(REDACTED_VALUE);
                out.push_str(&authority[at..]);
                count += 1;
            }
        } else {
            out.push_str(authority);
        }
        rest = &after[auth_end..];
    }
    out.push_str(rest);
    (out, count)
}

/// Redacts `key=value`, `key: value`, `"key": "value"`, `'key': 'value'`, and URL query parameters for secret-shaped
/// keys. Preserves the key name and surrounding punctuation so log structure stays readable.
fn redact_key_values(line: &str) -> (String, u64) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    let mut count = 0u64;

    while i < len {
        // Detect an optional quote before a key name.
        let (key_start, quote) = if (bytes[i] == b'"' || bytes[i] == b'\'') && i + 1 < len {
            (i + 1, Some(bytes[i]))
        } else {
            (i, None)
        };
        // A key only starts at a word boundary (start of line or non-key character).
        let at_boundary = quote.is_some() || i == 0 || !is_key_char(bytes[i - 1]);
        if at_boundary && key_start < len && is_key_char(bytes[key_start]) {
            let mut key_end = key_start;
            while key_end < len && is_key_char(bytes[key_end]) {
                key_end += 1;
            }
            let key = &line[key_start..key_end];
            let mut pos = key_end;
            if let Some(q) = quote {
                if pos < len && bytes[pos] == q {
                    pos += 1;
                } else {
                    // Not a quoted key; emit one char and continue.
                    let ch = line[i..].chars().next().unwrap();
                    out.push(ch);
                    i += ch.len_utf8();
                    continue;
                }
            }
            let sep_ws = pos;
            while pos < len && bytes[pos] == b' ' {
                pos += 1;
            }
            let sep = bytes.get(pos).copied();
            if is_secret_key(key) && matches!(sep, Some(b'=') | Some(b':')) {
                // Skip `scheme://` when a URL key isn't followed by a value separator (it's a bare scheme).
                let is_scheme = sep == Some(b':')
                    && bytes.get(pos + 1) == Some(&b'/')
                    && bytes.get(pos + 2) == Some(&b'/');
                if !is_scheme {
                    let mut val_start = pos + 1;
                    // Keep spaces between `:`/`=` and the value.
                    while val_start < len && matches!(bytes[val_start], b' ' | b'\t') {
                        val_start += 1;
                    }
                    // Keep a leading `Bearer ` / `Basic ` / `Token ` scheme label inside auth headers.
                    let mut prefix_end = val_start;
                    for scheme in ["Bearer ", "Basic ", "Token "] {
                        if len - val_start >= scheme.len()
                            && line.is_char_boundary(val_start + scheme.len())
                            && line[val_start..val_start + scheme.len()]
                                .eq_ignore_ascii_case(scheme)
                        {
                            prefix_end = val_start + scheme.len();
                            break;
                        }
                    }
                    // Determine value end (quoted or unquoted), keeping an already-redacted marker intact.
                    if prefix_end < len {
                        if line[prefix_end..].starts_with(REDACTED_VALUE) {
                            let end = prefix_end + REDACTED_VALUE.len();
                            out.push_str(&line[i..end]);
                            i = end;
                            continue;
                        }
                        let (val_slice_start, val_end, close_quote) =
                            if bytes[prefix_end] == b'"' || bytes[prefix_end] == b'\'' {
                                let vq = bytes[prefix_end];
                                let mut j = prefix_end + 1;
                                while j < len {
                                    if bytes[j] == b'\\' && j + 1 < len {
                                        j += 2;
                                        continue;
                                    }
                                    if bytes[j] == vq {
                                        break;
                                    }
                                    j += 1;
                                }
                                let end = j;
                                let cq = if j < len && bytes[j] == vq {
                                    Some(vq as char)
                                } else {
                                    None
                                };
                                (prefix_end + 1, end, cq)
                            } else if is_cookie_key(key) {
                                let mut j = prefix_end;
                                while j < len && !is_cookie_value_stop(bytes[j]) {
                                    j += 1;
                                }
                                while j > prefix_end && matches!(bytes[j - 1], b' ' | b'\t') {
                                    j -= 1;
                                }
                                (prefix_end, j, None)
                            } else {
                                let mut j = prefix_end;
                                while j < len && !is_value_stop(bytes[j]) {
                                    j += 1;
                                }
                                (prefix_end, j, None)
                            };
                        let raw_val = &line[val_slice_start..val_end];
                        let _ = sep_ws;
                        if !raw_val.is_empty() {
                            out.push_str(&line[i..val_slice_start]);
                            if raw_val == REDACTED_VALUE {
                                out.push_str(raw_val);
                            } else {
                                out.push_str(REDACTED_VALUE);
                                count += 1;
                            }
                            if let Some(cq) = close_quote {
                                out.push(cq);
                                i = val_end + 1;
                            } else {
                                i = val_end;
                            }
                            continue;
                        }
                    }
                }
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, count)
}

/// Redacts standalone `Bearer <token>` and `Basic <token>` values anywhere in a line.
fn redact_auth_schemes(line: &str) -> (String, u64) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    let mut count = 0u64;

    while i < len {
        let at_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if at_boundary {
            let mut matched = None;
            for scheme in ["Bearer ", "Basic "] {
                if len - i >= scheme.len()
                    && line.is_char_boundary(i + scheme.len())
                    && line[i..i + scheme.len()].eq_ignore_ascii_case(scheme)
                {
                    matched = Some(scheme.len());
                    break;
                }
            }
            if let Some(slen) = matched {
                let val_start = i + slen;
                if line[val_start..].starts_with(REDACTED_VALUE) {
                    let end = val_start + REDACTED_VALUE.len();
                    out.push_str(&line[i..end]);
                    i = end;
                    continue;
                }
                let mut val_end = val_start;
                while val_end < len && !is_value_stop(bytes[val_end]) {
                    val_end += 1;
                }
                if val_end > val_start {
                    let raw = &line[val_start..val_end];
                    out.push_str(&line[i..val_start]);
                    if raw == REDACTED_VALUE {
                        out.push_str(raw);
                    } else {
                        out.push_str(REDACTED_VALUE);
                        count += 1;
                    }
                    i = val_end;
                    continue;
                }
            }
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, count)
}

/// Whether `token` matches a well-known API key, access token, or JWT shape.
fn is_secret_token_shape(token: &str) -> bool {
    const PREFIX_MINS: &[(&str, usize)] = &[
        ("sk-ant-", 16),
        ("sk-proj-", 16),
        ("sk-or-", 16),
        ("sk-", 20),
        ("github_pat_", 20),
        ("ghp_", 16),
        ("gho_", 16),
        ("ghu_", 16),
        ("ghs_", 16),
        ("ghr_", 16),
        ("glpat-", 16),
        ("xoxb-", 16),
        ("xoxp-", 16),
        ("xoxa-", 16),
        ("xoxr-", 16),
        ("xoxs-", 16),
        ("npm_", 16),
        ("AIza", 24),
        ("ya29.", 16),
    ];
    for (prefix, min_len) in PREFIX_MINS {
        if token.starts_with(prefix) && token.len() >= *min_len {
            return true;
        }
    }
    // AWS access key ID: AKIA or ASIA followed by 16 uppercase alphanumeric chars.
    if (token.starts_with("AKIA") || token.starts_with("ASIA"))
        && token.len() == 20
        && token[4..]
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return true;
    }
    // JWT: eyJ... . eyJ... . sig
    if token.starts_with("eyJ") {
        let mut parts = token.split('.');
        if let (Some(h), Some(p), Some(s), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        {
            return h.len() >= 8 && p.starts_with("eyJ") && p.len() >= 8 && s.len() >= 8;
        }
    }
    false
}

/// Redacts standalone secret-shaped tokens (API keys, GitHub/AWS/Slack/Google tokens, JWTs).
fn redact_token_shapes(line: &str) -> (String, u64) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    let mut count = 0u64;

    while i < len {
        if is_token_char(bytes[i]) {
            let mut end = i;
            while end < len && is_token_char(bytes[end]) {
                end += 1;
            }
            let tok = &line[i..end];
            if is_secret_token_shape(tok) {
                out.push_str(REDACTED_VALUE);
                count += 1;
            } else {
                out.push_str(tok);
            }
            i = end;
        } else {
            let ch = line[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (out, count)
}

/// Redacts every secret-shaped value in a single log line, returning the sanitized text and how many values were
/// replaced.
pub fn redact_secrets(line: &str) -> (String, u64) {
    if line.contains("PRIVATE KEY-----") {
        return (REDACTED_VALUE.to_string(), 1);
    }
    let (s1, c1) = redact_url_userinfo(line);
    let (s2, c2) = redact_key_values(&s1);
    let (s3, c3) = redact_auth_schemes(&s2);
    let (s4, c4) = redact_token_shapes(&s3);
    (s4, c1 + c2 + c3 + c4)
}

/// Truncates `line` to at most [`MAX_LINE_BYTES`] bytes on a UTF-8 char boundary, appending an explicit note when cut.
fn cap_line(line: String) -> (String, bool) {
    if line.len() <= MAX_LINE_BYTES {
        return (line, false);
    }
    let mut end = MAX_LINE_BYTES;
    while end > 0 && !line.is_char_boundary(end) {
        end -= 1;
    }
    let cut = line.len() - end;
    let mut capped = line[..end].to_string();
    capped.push_str(&format!(" … {cut} more bytes not shown"));
    (capped, true)
}

/// Scans backwards from `offset` to determine whether `offset` falls inside a multi-line PEM private key block.
fn pem_state_before(path: &Path, offset: u64) -> io::Result<bool> {
    if offset == 0 {
        return Ok(false);
    }
    const CHUNK: u64 = 64 * 1024;
    const OVERLAP: u64 = 128;
    const MAX_SCAN: u64 = 1024 * 1024;
    let mut file = File::open(path)?;
    let mut end = offset;
    let min_pos = offset.saturating_sub(MAX_SCAN);
    while end > min_pos {
        let start = end.saturating_sub(CHUNK).max(min_pos);
        let len = (end - start) as usize;
        let mut buf = vec![0u8; len];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut buf)?;
        let text = String::from_utf8_lossy(&buf);
        for line in text.rsplit('\n') {
            if !line.contains("PRIVATE KEY-----") {
                continue;
            }
            let last_begin = line.rfind("-----BEGIN ");
            let last_end = line.rfind("-----END ");
            match (last_begin, last_end) {
                (Some(b), Some(e)) => return Ok(b > e),
                (Some(_), None) => return Ok(true),
                (None, Some(_)) => return Ok(false),
                (None, None) => {}
            }
        }
        if start == min_pos {
            break;
        }
        end = start.saturating_add(OVERLAP).min(end.saturating_sub(1));
    }
    Ok(false)
}

/// Reads the tail of `path` (or new complete lines after `params.after`), redacting secret-shaped values before any
/// line truncation and reporting every omitted byte, skipped line, cut line, and partial trailing byte.
pub fn read_daemon_log(path: &Path, params: &DaemonLogParams) -> io::Result<DaemonLogResult> {
    let max_lines = params
        .max_lines
        .unwrap_or(DEFAULT_TAIL_LINES)
        .clamp(1, MAX_TAIL_LINES) as usize;
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(DaemonLogResult {
                lines: Vec::new(),
                cursor: 0,
                generation: 0,
                truncated: false,
                omitted_bytes: 0,
                omitted_lines: 0,
                cut_lines: 0,
                partial_bytes: 0,
                redacted: 0,
                reset: false,
                missing: true,
            });
        }
        Err(err) => return Err(err),
    };
    let file_len = meta.len();
    let generation = file_generation(&meta);
    let rotated_bytes = fs::metadata(rotated_path(path))
        .map(|m| m.len())
        .unwrap_or(0);

    let (follow_from, reset) = match params.after {
        None => (None, false),
        Some(offset) => {
            let gen_changed = params.generation.is_some_and(|g| g != generation);
            if gen_changed || offset > file_len {
                (None, true)
            } else {
                (Some(offset), false)
            }
        }
    };

    if follow_from == Some(file_len) {
        return Ok(DaemonLogResult {
            lines: Vec::new(),
            cursor: file_len,
            generation,
            truncated: false,
            omitted_bytes: 0,
            omitted_lines: 0,
            cut_lines: 0,
            partial_bytes: 0,
            redacted: 0,
            reset: false,
            missing: false,
        });
    }

    let base_omitted_bytes = if follow_from.is_none() {
        rotated_bytes
    } else {
        0
    };
    let requested_start = follow_from.unwrap_or(0);
    let available = file_len.saturating_sub(requested_start);
    let (read_start, skipped_head) = if available > MAX_READ_BYTES {
        let start = file_len - MAX_READ_BYTES;
        (start, start - requested_start)
    } else {
        (requested_start, 0)
    };

    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(read_start))?;
    let to_read = (file_len - read_start) as usize;
    let mut buf = vec![0u8; to_read];
    let n = file.read(&mut buf)?;
    buf.truncate(n);

    // If we started in the middle of a line (skipped_head > 0), discard through the first newline.
    let (body_start, partial_head) = if skipped_head > 0 {
        match buf.iter().position(|&b| b == b'\n') {
            Some(nl) => (nl + 1, (nl + 1) as u64),
            None => {
                // Entire window is inside one unfinished line.
                return Ok(DaemonLogResult {
                    lines: Vec::new(),
                    cursor: read_start,
                    generation,
                    truncated: true,
                    omitted_bytes: base_omitted_bytes + skipped_head,
                    omitted_lines: 0,
                    cut_lines: 0,
                    partial_bytes: buf.len() as u64,
                    redacted: 0,
                    reset,
                    missing: false,
                });
            }
        }
    } else {
        (0, 0)
    };

    let slice = &buf[body_start..];
    let (complete_len, partial_bytes) = match slice.iter().rposition(|&b| b == b'\n') {
        Some(last_nl) => (last_nl + 1, (slice.len() - (last_nl + 1)) as u64),
        None => (0, slice.len() as u64),
    };
    let cursor = read_start + body_start as u64 + complete_len as u64;

    let complete = &slice[..complete_len];
    let mut raw_lines: Vec<&[u8]> = complete
        .split_inclusive(|&b| b == b'\n')
        .filter(|l| !l.is_empty())
        .collect();

    let mut omitted_bytes = base_omitted_bytes + skipped_head + partial_head;
    let mut omitted_lines = 0u64;
    let mut dropped_bytes = 0u64;
    if raw_lines.len() > max_lines {
        let drop_count = raw_lines.len() - max_lines;
        for dropped in &raw_lines[..drop_count] {
            dropped_bytes += dropped.len() as u64;
        }
        omitted_bytes += dropped_bytes;
        omitted_lines = drop_count as u64;
        raw_lines.drain(..drop_count);
    }

    let lines_start = read_start + body_start as u64 + dropped_bytes;
    let mut lines = Vec::with_capacity(raw_lines.len());
    let mut cut_lines = 0u64;
    let mut redacted = 0u64;
    let mut in_pem = pem_state_before(path, lines_start)?;

    for raw in raw_lines {
        let no_nl = raw.strip_suffix(b"\n").unwrap_or(raw);
        let trimmed = no_nl.strip_suffix(b"\r").unwrap_or(no_nl);
        let text = String::from_utf8_lossy(trimmed);
        let (clean, count) = if in_pem {
            if text.contains("-----END ") && text.contains("PRIVATE KEY-----") {
                in_pem = false;
            }
            (REDACTED_VALUE.to_string(), 1)
        } else if text.contains("-----BEGIN ") && text.contains("PRIVATE KEY-----") {
            if !(text.contains("-----END ") && text.contains("PRIVATE KEY-----")) {
                in_pem = true;
            }
            (REDACTED_VALUE.to_string(), 1)
        } else {
            redact_secrets(&text)
        };
        redacted += count;
        let (capped, was_cut) = cap_line(clean);
        if was_cut {
            cut_lines += 1;
        }
        lines.push(capped);
    }

    let truncated = omitted_bytes > 0 || omitted_lines > 0;
    Ok(DaemonLogResult {
        lines,
        cursor,
        generation,
        truncated,
        omitted_bytes,
        omitted_lines,
        cut_lines,
        partial_bytes,
        redacted,
        reset,
        missing: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[cfg(unix)]
    fn raw(file: &File) -> RawFd {
        std::os::fd::AsRawFd::as_raw_fd(file)
    }

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    /// A folder for one test; `Drop` removes the files in it by their own paths and then the folder.
    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Dir {
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let dir =
                std::env::temp_dir().join(format!("collide-logcap-{}-{n}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            for name in ["daemon.log", "daemon.log.1"] {
                let _ = fs::remove_file(self.0.join(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }

    fn len(path: &Path) -> u64 {
        fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    }

    #[test]
    fn the_log_stays_under_its_cap_and_keeps_one_rotated_file() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        let mut log = CappedLog::open(&log_path, 100).unwrap();
        for n in 0..50 {
            writeln!(log, "line number {n:04}").unwrap();
            assert!(len(&log_path) <= 100, "after line {n}");
        }
        let rotated = dir.0.join("daemon.log.1");
        assert!(len(&rotated) > 0 && len(&rotated) <= 100);
        let newest = fs::read_to_string(&log_path).unwrap();
        assert!(newest.contains("line number 0049"), "{newest}");
    }

    #[test]
    fn a_second_rotation_replaces_the_first_rotated_file() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        let mut log = CappedLog::open(&log_path, 40).unwrap();
        for n in 0..30 {
            writeln!(log, "entry {n:03}").unwrap();
        }
        let older = fs::read_to_string(dir.0.join("daemon.log.1")).unwrap();
        assert!(!older.contains("entry 000"), "{older}");
        assert_eq!(
            fs::read_dir(&dir.0).unwrap().count(),
            2,
            "only daemon.log and daemon.log.1"
        );
    }

    #[test]
    fn a_log_that_is_already_over_the_cap_rotates_on_the_first_write() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        fs::write(&log_path, "x".repeat(500)).unwrap();
        let mut log = CappedLog::open(&log_path, 100).unwrap();
        writeln!(log, "fresh").unwrap();
        assert_eq!(fs::read_to_string(&log_path).unwrap(), "fresh\n");
        assert_eq!(len(&dir.0.join("daemon.log.1")), 500);
    }

    #[test]
    fn a_single_write_over_the_cap_is_cut_to_the_cap() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        let mut log = CappedLog::open(&log_path, 10).unwrap();
        assert_eq!(log.write(&[b'y'; 50]).unwrap(), 50);
        assert_eq!(len(&log_path), 10);
    }

    #[cfg(unix)] // Windows has only standard error there, which a test cannot take.
    #[test]
    fn a_followed_descriptor_writes_to_the_current_log_after_two_rotations() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        // A descriptor of the test's own, standing for standard error under launchd.
        let mut followed = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .unwrap();
        assert!(fd_is_file(raw(&followed), &log_path));
        let mut log = CappedLog::open_following(&log_path, 40, Some(raw(&followed))).unwrap();
        for n in 0..30 {
            writeln!(log, "entry {n:03}").unwrap();
        }
        writeln!(followed, "panic message").unwrap();
        let current = fs::read_to_string(&log_path).unwrap();
        assert!(current.contains("panic message"), "{current}");
        assert!(fd_is_file(raw(&followed), &log_path));
    }

    #[cfg(unix)] // Windows has only standard error there, which a test cannot take.
    #[test]
    fn a_descriptor_on_another_file_is_not_the_log() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        fs::write(&log_path, "").unwrap();
        let other = File::open(dir.0.join("daemon.log")).unwrap();
        assert!(fd_is_file(raw(&other), &log_path));
        fs::write(dir.0.join("daemon.log.1"), "").unwrap();
        let elsewhere = File::open(dir.0.join("daemon.log.1")).unwrap();
        assert!(!fd_is_file(raw(&elsewhere), &log_path));
    }

    #[test]
    fn redacts_secret_shaped_values_and_keeps_normal_text() {
        let cases = [
            (
                "100 env GITHUB_TOKEN=ghp_1234567890abcdef1234567890 ok",
                "ghp_1234567890abcdef1234567890",
            ),
            (
                "101 api_key=\"sk-ant-api03-secretvalue1234567890\" done",
                "sk-ant-api03-secretvalue1234567890",
            ),
            (
                "102 {\"token\":\"super-secret-value-99\",\"status\":\"ok\"}",
                "super-secret-value-99",
            ),
            (
                "103 Authorization: Bearer my.secret.bearer-token-xyz",
                "my.secret.bearer-token-xyz",
            ),
            (
                "104 header Basic dXNlcjpwYXNz",
                "dXNlcjpwYXNz",
            ),
            (
                "105 fetch https://alice:hunter2@api.example.com/v1?token=abc123&page=2",
                "hunter2",
            ),
            (
                "106 DATABASE_URL=postgres://admin:pw123@db.internal:5432/app",
                "pw123",
            ),
            (
                "107 raw sk-proj-0123456789abcdef0123456789",
                "sk-proj-0123456789abcdef0123456789",
            ),
            (
                "108 aws AKIAIOSFODNN7EXAMPLE",
                "AKIAIOSFODNN7EXAMPLE",
            ),
            (
                "109 jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.SflKxwRJSMeKKF2QT4fwpMeJf36POk6y",
                "SflKxwRJSMeKKF2QT4fwpMeJf36POk6y",
            ),
        ];
        for (input, secret) in cases {
            let (out, count) = redact_secrets(input);
            assert!(!out.contains(secret), "leaked `{secret}` in `{out}`");
            assert!(out.contains(REDACTED_VALUE), "missing placeholder in `{out}`");
            assert!(count >= 1, "expected redaction count >= 1 for `{input}`");
            // Redaction is idempotent.
            let (again, count2) = redact_secrets(&out);
            assert_eq!(again, out);
            assert_eq!(count2, 0);
        }
        // Query param keeps non-secret sibling.
        let (q, _) = redact_secrets("GET /x?token=secretval&page=2");
        assert!(!q.contains("secretval"));
        assert!(q.contains("page=2"));
        // Normal prose untouched.
        let plain = "200 daemon started on pid 42 with 0 warnings";
        assert_eq!(redact_secrets(plain), (plain.to_string(), 0));
    }

    #[test]
    fn redacts_auth_schemes_case_insensitively_preserving_prefix() {
        let cases = [
            (
                "Authorization: BEARER upper.secret-token",
                "Authorization: BEARER [redacted]",
                "upper.secret-token",
            ),
            (
                "Authorization: bEaReR mixed.secret-token",
                "Authorization: bEaReR [redacted]",
                "mixed.secret-token",
            ),
            (
                "Authorization: basic dXNlcjpwYXNz",
                "Authorization: basic [redacted]",
                "dXNlcjpwYXNz",
            ),
            (
                "Authorization: TOKEN tok_secret_12345",
                "Authorization: TOKEN [redacted]",
                "tok_secret_12345",
            ),
        ];
        for (input, expected, secret) in cases {
            let (out, count) = redact_secrets(input);
            assert_eq!(out, expected);
            assert!(!out.contains(secret), "leaked `{secret}` in `{out}`");
            assert_eq!(count, 1);
            // Idempotent.
            let (again, count2) = redact_secrets(&out);
            assert_eq!(again, out);
            assert_eq!(count2, 0);
        }
    }

    #[test]
    fn redacts_full_cookie_header_values_across_semicolons() {
        let cases = [
            (
                "Cookie: session=abc; sid=xyz",
                "Cookie: [redacted]",
                &["session=abc", "sid=xyz"][..],
            ),
            (
                "Set-Cookie: session=abc; Path=/; HttpOnly",
                "Set-Cookie: [redacted]",
                &["session=abc", "Path=/", "HttpOnly"][..],
            ),
            (
                "Set-Cookie: session=abc; Expires=Wed, 21 Oct 2015 07:28:00 GMT; Path=/; HttpOnly",
                "Set-Cookie: [redacted]",
                &["session=abc", "21 Oct 2015", "HttpOnly"][..],
            ),
            (
                "{\"Cookie\": \"session=abc; sid=xyz\", \"status\": \"ok\"}",
                "{\"Cookie\": \"[redacted]\", \"status\": \"ok\"}",
                &["session=abc", "sid=xyz"][..],
            ),
            (
                "req (Cookie: session=abc; sid=xyz)",
                "req (Cookie: [redacted])",
                &["session=abc", "sid=xyz"][..],
            ),
        ];
        for (input, expected, secrets) in cases {
            let (out, count) = redact_secrets(input);
            assert_eq!(out, expected);
            for secret in secrets {
                assert!(!out.contains(secret), "leaked `{secret}` in `{out}`");
            }
            assert_eq!(count, 1);
            // Idempotent.
            let (again, count2) = redact_secrets(&out);
            assert_eq!(again, out);
            assert_eq!(count2, 0);
        }
        // Non-cookie keys still stop at `;`.
        let (non_cookie, count) = redact_secrets("token=abc; next=val");
        assert_eq!(non_cookie, "token=[redacted]; next=val");
        assert_eq!(count, 1);
    }

    #[test]
    fn reads_tail_follows_new_lines_reports_omissions_and_handles_rotation() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");

        // Missing file.
        let missing = read_daemon_log(&log_path, &DaemonLogParams::default()).unwrap();
        assert!(missing.missing);
        assert!(missing.lines.is_empty());

        // Seed 5 complete lines + 1 partial trailing line + a rotated file.
        fs::write(dir.0.join("daemon.log.1"), "older rotated line\n").unwrap();
        let initial = "1 line one\n2 line two\n3 line three\n4 line four\n5 token=secret-five\n6 part";
        fs::write(&log_path, initial).unwrap();

        let tail = read_daemon_log(
            &log_path,
            &DaemonLogParams {
                max_lines: Some(2),
                after: None,
                generation: None,
            },
        )
        .unwrap();
        assert!(!tail.missing);
        assert_eq!(tail.lines.len(), 2);
        assert_eq!(tail.lines[0], "4 line four");
        assert_eq!(tail.lines[1], "5 token=[redacted]");
        assert_eq!(tail.redacted, 1);
        assert!(tail.truncated);
        assert_eq!(tail.omitted_lines, 3);
        let expected_omitted_bytes =
            "older rotated line\n1 line one\n2 line two\n3 line three\n".len() as u64;
        assert_eq!(tail.omitted_bytes, expected_omitted_bytes);
        assert_eq!(tail.partial_bytes, "6 part".len() as u64);

        // Finish the partial line and append a new one.
        let mut f = OpenOptions::new().append(true).open(&log_path).unwrap();
        f.write_all(b"ial\n7 line seven\n").unwrap();
        f.flush().unwrap();

        let next = read_daemon_log(
            &log_path,
            &DaemonLogParams {
                max_lines: Some(50),
                after: Some(tail.cursor),
                generation: Some(tail.generation),
            },
        )
        .unwrap();
        assert!(!next.reset);
        assert_eq!(next.lines, vec!["6 partial", "7 line seven"]);
        assert_eq!(next.partial_bytes, 0);
        assert!(!next.truncated);

        // Truncate/rotate the log file: follow detects reset and reloads tail.
        fs::write(&log_path, "100 fresh\n").unwrap();
        let after_truncate = read_daemon_log(
            &log_path,
            &DaemonLogParams {
                max_lines: Some(50),
                after: Some(next.cursor),
                generation: Some(next.generation),
            },
        )
        .unwrap();
        assert!(after_truncate.reset);
        assert_eq!(after_truncate.lines, vec!["100 fresh"]);
    }

    #[test]
    fn file_generation_fits_js_safe_integer_and_round_trips_follow_poll() {
        // Mirrors macOS `(dev, ino)` values whose raw `dev.rotate_left(32) ^ ino` overflows 2^53 - 1
        // (e.g. `16_777_233 << 32 ^ 11 == 72_057_669_436_897_291`, rounded to `...300` by JS `JSON.parse`).
        let dev = 16_777_233u64;
        let ino = 11u64;
        let raw = dev.rotate_left(32) ^ ino;
        assert!(raw > MAX_SAFE_JS_INT, "fixture raw id must exceed 2^53 - 1");

        let generation = file_generation_from_ids(dev, ino);
        assert!(
            generation <= MAX_SAFE_JS_INT,
            "generation {generation} exceeds JS MAX_SAFE_INTEGER"
        );
        assert_eq!(
            (generation as f64) as u64,
            generation,
            "generation must round-trip losslessly via f64"
        );

        // Changing high bits above bit 52 still changes the folded generation.
        let other_dev = dev | (1u64 << 21);
        assert_ne!(generation, file_generation_from_ids(other_dev, ino));

        // Follow poll using the f64-round-tripped generation must not spuriously reset.
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        fs::write(&log_path, "1 first\n").unwrap();
        let tail = read_daemon_log(&log_path, &DaemonLogParams::default()).unwrap();
        assert!(tail.generation <= MAX_SAFE_JS_INT);
        let js_round_tripped = (tail.generation as f64) as u64;
        assert_eq!(js_round_tripped, tail.generation);

        let mut f = OpenOptions::new().append(true).open(&log_path).unwrap();
        f.write_all(b"2 second\n").unwrap();
        f.flush().unwrap();

        let follow = read_daemon_log(
            &log_path,
            &DaemonLogParams {
                max_lines: Some(50),
                after: Some(tail.cursor),
                generation: Some(js_round_tripped),
            },
        )
        .unwrap();
        assert!(!follow.reset);
        assert_eq!(follow.lines, vec!["2 second"]);
    }

    #[test]
    fn redacts_pem_blocks_and_caps_long_lines_after_redaction() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        let long_secret = format!("token={}\n", "z".repeat(MAX_LINE_BYTES + 200));
        let long_plain = format!("{}\n", "a".repeat(MAX_LINE_BYTES + 50));
        let pem = concat!(
            "-----BEGIN RSA PRIVATE KEY-----\n",
            "MIIEowIBAAKCAQEAsupersecretkeybody\n",
            "-----END RSA PRIVATE KEY-----\n",
        );
        fs::write(&log_path, format!("{pem}{long_secret}{long_plain}")).unwrap();

        let res = read_daemon_log(&log_path, &DaemonLogParams::default()).unwrap();
        assert_eq!(res.lines[0], REDACTED_VALUE);
        assert_eq!(res.lines[1], REDACTED_VALUE);
        assert_eq!(res.lines[2], REDACTED_VALUE);
        assert_eq!(res.lines[3], "token=[redacted]");
        assert!(!res.lines[3].contains('z'));
        assert!(res.lines[4].contains("… 50 more bytes not shown"));
        assert_eq!(res.cut_lines, 1);
    }

    #[test]
    fn tail_truncation_inside_pem_private_key_still_redacts_body() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        let content = concat!(
            "1 startup\n",
            "-----BEGIN RSA PRIVATE KEY-----\n",
            "MIIEowIBAAKCAQEAsupersecretkeyline1\n",
            "MIIEowIBAAKCAQEAsupersecretkeyline2\n",
            "-----END RSA PRIVATE KEY-----\n",
            "2 after\n",
        );
        fs::write(&log_path, content).unwrap();

        let res = read_daemon_log(
            &log_path,
            &DaemonLogParams {
                max_lines: Some(4),
                after: None,
                generation: None,
            },
        )
        .unwrap();
        assert_eq!(
            res.lines,
            vec![REDACTED_VALUE, REDACTED_VALUE, REDACTED_VALUE, "2 after"]
        );
        assert_eq!(res.redacted, 3);
    }

    #[test]
    fn follow_poll_across_pem_private_key_boundary_redacts_body() {
        let dir = Dir::new();
        let log_path = dir.0.join("daemon.log");
        fs::write(&log_path, "1 ok\n-----BEGIN EC PRIVATE KEY-----\n").unwrap();

        let first = read_daemon_log(&log_path, &DaemonLogParams::default()).unwrap();
        assert_eq!(first.lines, vec!["1 ok", REDACTED_VALUE]);

        let mut f = OpenOptions::new().append(true).open(&log_path).unwrap();
        f.write_all(b"MHcCAQEEIsupersecretbody\n-----END EC PRIVATE KEY-----\n2 ok\n")
            .unwrap();
        f.flush().unwrap();

        let second = read_daemon_log(
            &log_path,
            &DaemonLogParams {
                max_lines: Some(50),
                after: Some(first.cursor),
                generation: Some(first.generation),
            },
        )
        .unwrap();
        assert!(!second.reset);
        assert_eq!(
            second.lines,
            vec![REDACTED_VALUE, REDACTED_VALUE, "2 ok"]
        );
        assert_eq!(second.redacted, 2);
    }
}
