//! Antigravity CLI (`agy acp --stdio`) profile and permission policy (ts-0500-kn, ts-0501-xw).
//!
//! Measured against `agy 1.6.5` (see `docs/research/agy-builder-spike.md`):
//! - Speaks ACP over stdio with `session/new`, `session/resume`, `session/load`, `session/set_model`,
//!   `mcpCapabilities.http: true`, and `_meta.antigravity.turnUsage`.
//! - Always emits `session/request_permission` with only `allow_once` and `reject_once` (no "always").
//! - `--settings` `permissions.deny` did NOT block commands in print mode, so Collide enforces
//!   `collide_core::never_list::check` directly inside the ACP permission handler before queueing or allowing.

use super::profile::AcpProfile;
use collide_core::agent::{
    Asks, PermissionOptionKind, PermissionReply, PermissionRequest, Support, ToolKind,
    UsageQuality, UsageReport, UsageScope,
};
use collide_core::never_list;

pub const ANTIGRAVITY_AGENT: &str = "antigravity";
pub const ANTIGRAVITY_PROGRAM: &str = "agy";

/// Default `configOptions` model IDs returned by `agy acp` `session/new` (`thought_level` defaults to `high`).
pub const MODEL_HELIUM: &str = "gemini-helium";
pub const MODEL_NEON: &str = "gemini-4-neon";
pub const MODEL_CARBON: &str = "gemini-4-carbon";
pub const MODEL_HYDROGEN: &str = "gemini-4-hydrogen";

/// Whether `agent` names Antigravity (`antigravity` or its CLI binary name `agy`).
pub fn is_antigravity(agent: &str) -> bool {
    matches!(
        agent.trim().to_ascii_lowercase().as_str(),
        "antigravity" | "agy"
    )
}

/// Maps a role/workflow model alias (or combined `<model>-<effort>` ID) to an `agy acp` `configOptions` model ID.
pub fn resolve_model_id(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "helium" | "balanced" | "fast" => MODEL_HELIUM.to_string(),
        "neon" | "strong" => MODEL_NEON.to_string(),
        "carbon" => MODEL_CARBON.to_string(),
        "hydrogen" => MODEL_HYDROGEN.to_string(),
        _ => {
            for suffix in ["-xhigh", "-high", "-medium", "-low"] {
                if let Some(base) = lower.strip_suffix(suffix) {
                    return base.to_string();
                }
            }
            raw.trim().to_string()
        }
    }
}

/// The ACP profile for `agy acp --stdio --disable-telemetry`.
pub fn antigravity_profile() -> AcpProfile {
    let mut profile = AcpProfile::new(
        ANTIGRAVITY_AGENT,
        ANTIGRAVITY_PROGRAM,
        vec![
            "acp".to_string(),
            "--stdio".to_string(),
            "--disable-telemetry".to_string(),
        ],
    );
    profile.env_strip = crate::adapters::claude::env_strip();
    profile.resume_argv = Some(vec![
        ANTIGRAVITY_PROGRAM.to_string(),
        "--conversation".to_string(),
    ]);
    profile.usage_report = UsageReport {
        support: Support::Yes,
        granularity: vec![UsageScope::Turn],
        cost: Support::No,
        cache_write_tiers: Support::No,
        context: Support::Yes,
        quality: Some(UsageQuality::Partial),
    };
    profile.output_includes_thoughts = false;
    profile.limit_signal = Support::Unknown;
    profile.asks = Asks::Always;
    profile
}

/// Extracts the shell command string from an ACP permission request, if any.
pub fn command_of_request(request: &PermissionRequest) -> Option<String> {
    if let Some(input) = &request.input {
        for key in ["CommandLine", "command", "cmd"] {
            if let Some(cmd) = input.get(key).and_then(|v| v.as_str()) {
                return Some(cmd.to_string());
            }
        }
    }
    if request.kind == ToolKind::Execute {
        return request.tool.clone();
    }
    None
}

/// Checks whether every write target path of `request` stays strictly inside `allowed_dir` (no `..` escapes).
fn all_paths_inside(request: &PermissionRequest, allowed_dir: &std::path::Path) -> bool {
    let mut paths: Vec<std::path::PathBuf> =
        request.paths.iter().map(std::path::PathBuf::from).collect();
    if let Some(input) = &request.input {
        for key in ["Path", "TargetFile", "path", "file_path"] {
            if let Some(p) = input.get(key).and_then(|v| v.as_str()) {
                paths.push(std::path::PathBuf::from(p));
            }
        }
    }
    if paths.is_empty() {
        return false;
    }
    paths.iter().all(|p| {
        p.is_absolute()
            && !p
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
            && p.starts_with(allowed_dir)
    })
}

/// Enforces Collide's never-list, read-only role restrictions (while permitting report writes inside
/// `allowed_write_dir`), and optional `--away` auto-approval on an Antigravity ACP `session/request_permission`
/// request.
///
/// Returns `Some(reply)` to answer immediately, or `None` to hold the request for the owner's Queue.
pub fn check_permission(
    request: &PermissionRequest,
    read_only: bool,
    away: bool,
    allowed_write_dir: Option<&std::path::Path>,
) -> Option<PermissionReply> {
    let can_deny = request
        .options
        .iter()
        .any(|opt| opt.kind == PermissionOptionKind::RejectOnce);
    let can_allow = request
        .options
        .iter()
        .any(|opt| opt.kind == PermissionOptionKind::AllowOnce);

    // 1. Never-list commands are ALWAYS denied immediately, even in --away mode.
    if let Some(cmd) = command_of_request(request)
        && let Err(rule) = never_list::check(&cmd)
    {
        return can_deny.then(|| PermissionReply::Deny {
            message: Some(rule.message),
        });
    }

    // 2. Read-only roles cannot modify repo files, but may write their own reports under `allowed_write_dir`.
    if read_only && matches!(request.kind, ToolKind::Edit | ToolKind::Delete | ToolKind::Move) {
        let in_phase_dir =
            allowed_write_dir.is_some_and(|dir| all_paths_inside(request, dir));
        if !in_phase_dir {
            return can_deny.then(|| PermissionReply::Deny {
                message: Some("read-only phase cannot modify files".to_string()),
            });
        }
    }

    // 3. In --away mode, auto-allow remaining safe tool calls (one-time allow_once only).
    if away && can_allow {
        return Some(PermissionReply::Allow {});
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::agent::PermissionOption;
    use serde_json::json;

    fn req(kind: ToolKind, cmd: Option<&str>) -> PermissionRequest {
        PermissionRequest {
            id: "1".into(),
            kind,
            tool_call_id: "tc-1".into(),
            tool: cmd.map(str::to_string),
            input: cmd.map(|c| json!({ "CommandLine": c })),
            reason: None,
            reason_type: None,
            paths: Vec::new(),
            options: vec![
                PermissionOption {
                    id: "allow".into(),
                    name: "Allow".into(),
                    kind: PermissionOptionKind::AllowOnce,
                },
                PermissionOption {
                    id: "deny".into(),
                    name: "Deny".into(),
                    kind: PermissionOptionKind::RejectOnce,
                },
            ],
        }
    }

    #[test]
    fn resolves_aliases_and_strips_effort_suffixes() {
        assert_eq!(resolve_model_id("helium"), MODEL_HELIUM);
        assert_eq!(resolve_model_id("balanced"), MODEL_HELIUM);
        assert_eq!(resolve_model_id("fast"), MODEL_HELIUM);
        assert_eq!(resolve_model_id("neon"), MODEL_NEON);
        assert_eq!(resolve_model_id("strong"), MODEL_NEON);
        assert_eq!(resolve_model_id("gemini-helium-high"), MODEL_HELIUM);
        assert_eq!(resolve_model_id("gemini-4-neon-xhigh"), MODEL_NEON);
        assert_eq!(resolve_model_id("gemini-4-carbon"), MODEL_CARBON);
    }

    #[test]
    fn denies_never_list_even_when_away() {
        let r = req(ToolKind::Execute, Some("git push --force origin main"));
        assert!(matches!(
            check_permission(&r, false, true, None),
            Some(PermissionReply::Deny { .. })
        ));
    }

    #[test]
    fn denies_repo_edits_for_read_only_role_but_allows_phase_dir_reports() {
        let phase_dir = std::path::Path::new("/tmp/runs/run-1/r1a");
        let r = req(ToolKind::Edit, None);
        assert!(matches!(
            check_permission(&r, true, true, Some(phase_dir)),
            Some(PermissionReply::Deny { .. })
        ));
        assert_eq!(
            check_permission(&r, false, true, Some(phase_dir)),
            Some(PermissionReply::Allow {})
        );

        let mut report = req(ToolKind::Edit, None);
        report.input = Some(json!({ "Path": "/tmp/runs/run-1/r1a/findings.md" }));
        assert_eq!(
            check_permission(&report, true, true, Some(phase_dir)),
            Some(PermissionReply::Allow {})
        );

        let mut escape = req(ToolKind::Edit, None);
        escape.input = Some(json!({ "Path": "/tmp/runs/run-1/r1a/../repo/src/lib.rs" }));
        assert!(matches!(
            check_permission(&escape, true, true, Some(phase_dir)),
            Some(PermissionReply::Deny { .. })
        ));
    }

    #[test]
    fn queues_safe_calls_when_not_away_and_allows_when_away() {
        let r = req(ToolKind::Execute, Some("cargo test -p collide-core"));
        assert_eq!(check_permission(&r, false, false, None), None);
        assert_eq!(
            check_permission(&r, false, true, None),
            Some(PermissionReply::Allow {})
        );
    }
}
