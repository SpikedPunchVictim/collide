//! Pure macOS Seatbelt (SBPL) profile generator for Stage 3f whole-process containment (0.1, Same-user reality;
//! Stage 3f, "The profile").
//!
//! `core` is sans-IO, so this module renders SBPL text from already-resolved real paths without touching the
//! filesystem or spawning processes. `host` resolves the paths, attaches the egress proxy port, and invokes
//! `sandbox-exec -p` from `collide shim`.
//!
//! ## Rule precedence
//!
//! In Seatbelt SBPL, **the last matching rule wins**:
//! 1. `(deny default)` denies writes, network, IPC/mach, Apple Events, and preference writes by default.
//! 2. Reads start with `(allow file-read*)`, then `(deny file-read* ...)` for every secret/data/workspace/token entry,
//!    then `(allow file-read* ...)` for the run's own allowed subtrees (worktree, run folder, temp, toolchain cache,
//!    daemon socket), and finally a terminal `(deny file-read* (literal <token_file>))` so the owner's CLI token can
//!    never be reopened even when it lives inside `data_dir`.
//! 3. Writes start denied by default, allow each [`SandboxPlan::writable`] root (and standard device nulls), and end
//!    with explicit `(deny file-write* ...)` rules for [`SandboxPlan::git_protected_files`] and
//!    [`SandboxPlan::git_protected_dirs`].
//! 4. Network starts denied by default, allowing only the run's loopback egress proxy port, explicit unix sockets (the
//!    daemon socket), and—when `allow_loopback_bind` is enabled for gates such as Vitest—loopback bind/inbound/outbound.

use crate::sandbox_plan::{SandboxPlan, WriteKind};
use std::fmt;
use std::path::{Path, PathBuf};

/// Placeholder substituted by the shim once its ephemeral loopback egress proxy port is bound.
pub const PROXY_PORT_PLACEHOLDER: &str = "{{COLLIDE_PROXY_PORT}}";

/// Whether a read-deny entry matches a directory subtree or a single file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadDenyKind {
    Folder,
    File,
}

/// One resolved read-deny path rendered into the Seatbelt profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadDenyPath {
    pub path: PathBuf,
    pub kind: ReadDenyKind,
}

/// Network allowances for a whole-process Seatbelt profile.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeatbeltNetwork {
    /// Loopback port of the run's egress proxy (`None` if no proxy is attached, or `Some(0)` to emit
    /// [`PROXY_PORT_PLACEHOLDER`] for runtime substitution by the shim).
    pub proxy_port: Option<u16>,
    /// Allow binding, accepting, and connecting on loopback (`localhost:*`) for local test servers (e.g. Vitest).
    pub allow_loopback_bind: bool,
    /// Allow outbound Unix domain sockets to these exact real paths (e.g. `daemon_socket`).
    pub unix_sockets: Vec<PathBuf>,
}

/// Everything needed to render a deterministic macOS Seatbelt profile for one contained process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatbeltConfig {
    pub plan: SandboxPlan,
    /// Resolved secret/data/workspace/token read-deny entries.
    pub read_denies: Vec<ReadDenyPath>,
    /// Resolved read-allow exceptions carved back out of `read_denies` (e.g. worktree, run_dir, toolchain cache).
    pub read_allows: Vec<PathBuf>,
    /// Staged chat attachments directory re-denied after `read_allows` (`ts-0548-at`).
    pub attachment_dir_deny: Option<PathBuf>,
    /// Exact staged files inside `attachment_dir_deny` re-allowed as literals after the deny.
    pub attachment_allows: Vec<PathBuf>,
    /// Network rules (proxy port, daemon socket, optional loopback test-server bind).
    pub network: SeatbeltNetwork,
    /// Additional mach lookup service names beyond the minimal baseline (e.g. for Chromium/Playwright gates).
    pub extra_mach_services: Vec<String>,
}

/// Why a Seatbelt profile could not be rendered safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeatbeltError {
    /// A path is not valid UTF-8 or contains control characters (NUL, CR, LF) that cannot be safely placed in SBPL.
    UnsafePath { context: &'static str, path: String },
    /// A path is not absolute.
    RelativePath { context: &'static str, path: String },
    /// A mach service name contains unsafe characters.
    UnsafeService { service: String },
}

impl fmt::Display for SeatbeltError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeatbeltError::UnsafePath { context, path } => {
                write!(
                    f,
                    "seatbelt {context} path {path:?} contains unsafe characters"
                )
            }
            SeatbeltError::RelativePath { context, path } => {
                write!(f, "seatbelt {context} path {path:?} must be absolute")
            }
            SeatbeltError::UnsafeService { service } => {
                write!(
                    f,
                    "seatbelt mach service {service:?} contains unsafe characters"
                )
            }
        }
    }
}

impl std::error::Error for SeatbeltError {}

/// Minimal macOS mach lookup services required by standard CLI tools (`sh`, `git`, `python3`, `node`, `cargo`)
/// without opening Keychain, LaunchServices, `launchctl`, or Apple Events.
pub const BASE_MACH_SERVICES: [&str; 4] = [
    "com.apple.system.logger",
    "com.apple.system.notification_center",
    "com.apple.SystemConfiguration.configd",
    "com.apple.bsd.dirhelper",
];

/// Renders the Seatbelt (SBPL) profile text for `config`.
pub fn render_profile(config: &SeatbeltConfig) -> Result<String, SeatbeltError> {
    let mut out = String::new();
    out.push_str("(version 1)\n");
    out.push_str("(deny default)\n\n");

    // Process execution, signals within self/children, sysctl, metadata, ioctl, and pseudo-tty.
    out.push_str("; Process & baseline runtime\n");
    out.push_str("(allow process-exec)\n");
    out.push_str("(allow process-fork)\n");
    out.push_str("(allow process-info* (target same-sandbox))\n");
    out.push_str("(allow signal (target same-sandbox))\n");
    out.push_str("(allow sysctl-read)\n");
    out.push_str("(allow file-read-metadata)\n");
    out.push_str("(allow file-ioctl)\n");
    out.push_str("(allow pseudo-tty)\n");
    out.push_str("(allow ipc-posix-shm-read-data)\n");
    out.push_str("(allow ipc-posix-shm-write-data)\n");
    out.push_str("(allow ipc-posix-shm-write-create)\n\n");

    // Minimal mach lookups (denies Keychain, LaunchServices, launchctl, Apple Events by default).
    out.push_str("; Minimal mach lookups (IPC denied by default)\n");
    out.push_str("(allow mach-lookup\n");
    for service in BASE_MACH_SERVICES {
        out.push_str(&format!("  (global-name \"{}\")\n", escape_sbpl(service)));
    }
    for service in &config.extra_mach_services {
        validate_service(service)?;
        out.push_str(&format!("  (global-name \"{}\")\n", escape_sbpl(service)));
    }
    out.push_str(")\n\n");

    // Reads: allow by default, deny secret/data/workspace/token paths, reopen explicit run allows,
    // and always re-deny the owner's CLI token last.
    out.push_str(
        "; File reads: allow default, deny secrets and other runs, keep run's own paths\n",
    );
    out.push_str("(allow file-read*)\n");
    if !config.read_denies.is_empty() {
        out.push_str("(deny file-read*\n");
        for entry in &config.read_denies {
            let path = check_path("read-deny", &entry.path)?;
            match entry.kind {
                ReadDenyKind::Folder => {
                    out.push_str(&format!("  (subpath \"{}\")\n", escape_sbpl(path)));
                }
                ReadDenyKind::File => {
                    out.push_str(&format!("  (literal \"{}\")\n", escape_sbpl(path)));
                }
            }
        }
        out.push_str(")\n");
    }
    if !config.read_allows.is_empty() {
        out.push_str("(allow file-read*\n");
        for path in &config.read_allows {
            let text = check_path("read-allow", path)?;
            out.push_str(&format!("  (subpath \"{}\")\n", escape_sbpl(text)));
        }
        out.push_str(")\n");
    }
    // Re-deny staged chat attachments after read_allows, then allow only exact sent files.
    if let Some(dir) = &config.attachment_dir_deny {
        let text = check_path("attachments-dir", dir)?;
        out.push_str(&format!(
            "(deny file-read* (subpath \"{}\"))\n",
            escape_sbpl(text)
        ));
        if !config.attachment_allows.is_empty() {
            out.push_str("(allow file-read*\n");
            for path in &config.attachment_allows {
                let text = check_path("attachment-allow", path)?;
                out.push_str(&format!("  (literal \"{}\")\n", escape_sbpl(text)));
            }
            out.push_str(")\n");
        }
    }
    // Always re-deny the owner's CLI token file last so it cannot be reopened by a parent allow.
    let token_file = check_path("token-file", &config.plan.token_file)?;
    out.push_str(&format!(
        "(deny file-read* (literal \"{}\"))\n\n",
        escape_sbpl(token_file)
    ));

    // Writes: denied by default; allow standard devices and SandboxPlan::writable() entries,
    // then explicitly re-deny git pointer/config/hooks/info files.
    out.push_str("; File writes: denied by default, allowed only in worktree/temp/git/toolchain\n");
    out.push_str("(allow file-write*\n");
    for dev in [
        "/dev/null",
        "/dev/zero",
        "/dev/tty",
        "/dev/dtracehelper",
        "/dev/random",
        "/dev/urandom",
    ] {
        out.push_str(&format!("  (literal \"{dev}\")\n"));
    }
    out.push_str("  (subpath \"/dev/fd\")\n");
    for writable in config.plan.writable() {
        let raw = check_path("write-allow", &writable.path)?;
        if writable.kind == WriteKind::Extra
            && let Some(prefix) = raw.strip_suffix("**")
        {
            let regex = format!("^{}.*", escape_sbpl_regex(prefix));
            out.push_str(&format!("  (regex #\"{}\")\n", escape_sbpl(&regex)));
            continue;
        }
        if writable.kind == WriteKind::Git
            && writable
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "packed-refs" || n == "packed-refs.lock")
        {
            out.push_str(&format!("  (literal \"{}\")\n", escape_sbpl(raw)));
        } else {
            out.push_str(&format!("  (subpath \"{}\")\n", escape_sbpl(raw)));
        }
    }
    out.push_str(")\n");

    // Re-deny git pointer/config/hooks/info files so a contained process cannot hijack host git calls.
    out.push_str("(deny file-write*\n");
    for file in config.plan.git_protected_files() {
        let text = check_path("git-protected-file", &file)?;
        out.push_str(&format!("  (literal \"{}\")\n", escape_sbpl(text)));
    }
    for dir in config.plan.git_protected_dirs() {
        let text = check_path("git-protected-dir", &dir)?;
        out.push_str(&format!("  (subpath \"{}\")\n", escape_sbpl(text)));
    }
    out.push_str(")\n\n");

    // Network: denied by default; allow only proxy loopback port, explicit unix sockets, and optional loopback bind.
    out.push_str("; Network: denied by default; proxy and explicit sockets only\n");
    if config.network.allow_loopback_bind {
        out.push_str("(allow network-bind (local ip \"localhost:*\"))\n");
        out.push_str("(allow network-inbound (local ip \"localhost:*\"))\n");
        out.push_str("(allow network-outbound (remote ip \"localhost:*\"))\n");
    } else if let Some(port) = config.network.proxy_port {
        if port == 0 {
            out.push_str(&format!(
                "(allow network-outbound (remote ip \"localhost:{PROXY_PORT_PLACEHOLDER}\"))\n"
            ));
        } else {
            out.push_str(&format!(
                "(allow network-outbound (remote ip \"localhost:{port}\"))\n"
            ));
        }
    }
    for socket in &config.network.unix_sockets {
        let text = check_path("unix-socket", socket)?;
        out.push_str(&format!(
            "(allow network-outbound (literal \"{}\"))\n",
            escape_sbpl(text)
        ));
    }

    // Explicitly reinforce preference write denial (already denied by default).
    out.push_str("\n; Explicit denials for host-affecting macOS surfaces\n");
    out.push_str("(deny user-preference-write)\n");
    out.push_str("(deny appleevent-send)\n");

    Ok(out)
}

/// Replaces [`PROXY_PORT_PLACEHOLDER`] in a rendered profile with the actual bound loopback port.
pub fn bind_proxy_port(profile: &str, port: u16) -> String {
    profile.replace(PROXY_PORT_PLACEHOLDER, &port.to_string())
}

fn check_path<'a>(context: &'static str, path: &'a Path) -> Result<&'a str, SeatbeltError> {
    let text = path.to_str().ok_or_else(|| SeatbeltError::UnsafePath {
        context,
        path: path.display().to_string(),
    })?;
    if !text.starts_with('/') {
        return Err(SeatbeltError::RelativePath {
            context,
            path: text.to_string(),
        });
    }
    if text.chars().any(|c| c == '\0' || c == '\n' || c == '\r') {
        return Err(SeatbeltError::UnsafePath {
            context,
            path: text.to_string(),
        });
    }
    Ok(text)
}

fn validate_service(service: &str) -> Result<(), SeatbeltError> {
    if service.is_empty()
        || !service
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err(SeatbeltError::UnsafeService {
            service: service.to_string(),
        });
    }
    Ok(())
}

fn escape_sbpl(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out
}

fn escape_sbpl_regex(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if matches!(
            ch,
            '\\' | '.' | '+' | '*' | '?' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '|'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard_mode::GuardMode;
    use crate::sandbox_plan::ToolchainWrites;

    fn sample_plan() -> SandboxPlan {
        SandboxPlan {
            mode: GuardMode::Contained,
            worktree: PathBuf::from("/private/tmp/work/wt-1"),
            git_dir: PathBuf::from("/private/tmp/repo/.git"),
            worktree_name: "wt-1".to_string(),
            run_temp: PathBuf::from("/private/tmp/run-tmp-1"),
            toolchain: Some(ToolchainWrites {
                cache: PathBuf::from("/private/tmp/data/toolchains/board-1"),
                lock_folders: vec![PathBuf::from("/private/tmp/pnpm-dir-locks-501")],
            }),
            write_paths: vec!["/private/tmp/cdt-**".to_string()],
            hosts: vec!["crates.io".to_string()],
            guard_hook: PathBuf::from("/usr/local/bin/collide-guard"),
            daemon_socket: PathBuf::from("/private/tmp/data/daemon.sock"),
            home: PathBuf::from("/Users/alice"),
            uid: 501,
            data_dir: PathBuf::from("/private/tmp/data"),
            workspaces_dir: PathBuf::from("/private/tmp/work"),
            run_dir: PathBuf::from("/private/tmp/data/runs/r1"),
            token_file: PathBuf::from("/private/tmp/data/cli.token"),
            blank_env: vec![],
        }
    }

    // The profile is for macOS, and `Path::join` writes `\` on Windows.
    #[cfg(unix)]
    #[test]
    fn renders_default_deny_reads_writes_git_protections_and_proxy() {
        let plan = sample_plan();
        let config = SeatbeltConfig {
            read_denies: vec![
                ReadDenyPath {
                    path: PathBuf::from("/Users/alice/.ssh"),
                    kind: ReadDenyKind::Folder,
                },
                ReadDenyPath {
                    path: PathBuf::from("/Users/alice/.npmrc"),
                    kind: ReadDenyKind::File,
                },
                ReadDenyPath {
                    path: plan.data_dir.clone(),
                    kind: ReadDenyKind::Folder,
                },
            ],
            read_allows: vec![
                plan.worktree.clone(),
                plan.run_dir.clone(),
                plan.run_temp.clone(),
                PathBuf::from("/private/tmp/data/toolchains/board-1"),
            ],
            attachment_dir_deny: None,
            attachment_allows: vec![],
            network: SeatbeltNetwork {
                proxy_port: Some(43210),
                allow_loopback_bind: false,
                unix_sockets: vec![plan.daemon_socket.clone()],
            },
            extra_mach_services: vec![],
            plan,
        };
        let text = render_profile(&config).unwrap();
        assert!(text.starts_with("(version 1)\n(deny default)\n"));
        assert!(text.contains("(subpath \"/Users/alice/.ssh\")"));
        assert!(text.contains("(literal \"/Users/alice/.npmrc\")"));
        assert!(text.contains("(deny file-read* (literal \"/private/tmp/data/cli.token\"))"));
        assert!(text.contains("(subpath \"/private/tmp/work/wt-1\")"));
        assert!(text.contains("(regex #\"^/private/tmp/cdt-.*\")"));
        assert!(text.contains("(literal \"/private/tmp/work/wt-1/.git\")"));
        assert!(text.contains("(literal \"/private/tmp/repo/.git/worktrees/wt-1/commondir\")"));
        assert!(text.contains("(subpath \"/private/tmp/repo/.git/hooks\")"));
        assert!(text.contains("(allow network-outbound (remote ip \"localhost:43210\"))"));
        assert!(
            text.contains("(allow network-outbound (literal \"/private/tmp/data/daemon.sock\"))")
        );
        assert!(text.contains("(deny user-preference-write)"));
        assert!(text.contains("(deny appleevent-send)"));
    }

    #[test]
    fn placeholder_port_is_substituted_cleanly() {
        let plan = sample_plan();
        let config = SeatbeltConfig {
            plan,
            read_denies: vec![],
            read_allows: vec![],
            attachment_dir_deny: None,
            attachment_allows: vec![],
            network: SeatbeltNetwork {
                proxy_port: Some(0),
                allow_loopback_bind: false,
                unix_sockets: vec![],
            },
            extra_mach_services: vec![],
        };
        let template = render_profile(&config).unwrap();
        assert!(template.contains(PROXY_PORT_PLACEHOLDER));
        let bound = bind_proxy_port(&template, 51234);
        assert!(!bound.contains(PROXY_PORT_PLACEHOLDER));
        assert!(bound.contains("(allow network-outbound (remote ip \"localhost:51234\"))"));
    }

    #[test]
    fn refuses_relative_and_newline_injected_paths() {
        let mut plan = sample_plan();
        plan.worktree = PathBuf::from("relative/wt");
        let config = SeatbeltConfig {
            plan,
            read_denies: vec![],
            read_allows: vec![],
            attachment_dir_deny: None,
            attachment_allows: vec![],
            network: SeatbeltNetwork::default(),
            extra_mach_services: vec![],
        };
        assert!(matches!(
            render_profile(&config),
            Err(SeatbeltError::RelativePath { .. })
        ));

        let mut plan = sample_plan();
        plan.worktree = PathBuf::from("/private/tmp/bad\n(allow default)");
        let config = SeatbeltConfig {
            plan,
            read_denies: vec![],
            read_allows: vec![],
            attachment_dir_deny: None,
            attachment_allows: vec![],
            network: SeatbeltNetwork::default(),
            extra_mach_services: vec![],
        };
        assert!(matches!(
            render_profile(&config),
            Err(SeatbeltError::UnsafePath { .. })
        ));
    }
}
