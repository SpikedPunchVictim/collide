//! Promote owner rulings and dismissed review findings to repository agent instructions (ts-0331-jy).
//!
//! Strictly person-only: agent-initiated instruction edits remain flagged by Collide's instruction-edit warnings,
//! while person-approved promotions update the chosen instructions file (default `CLAUDE.md`) atomically and can
//! optionally record a single-file commit on the base checkout.

use crate::atomic_write::write_atomically;
use crate::record::record_touched;
use collide_core::change::ActorKind;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// Heading created or appended to inside the target instructions file.
pub const RULINGS_HEADING: &str = "## Review Rulings";

/// Request to promote a ruling or dismissed finding into a repo instructions file.
#[derive(Debug, Clone)]
pub struct PromoteRequest {
    pub repo_root: PathBuf,
    /// Relative path inside `repo_root` (defaults to `CLAUDE.md`).
    pub target_rel_path: String,
    pub rule_text: String,
    pub source_label: Option<String>,
    pub actor: ActorKind,
    /// When true, commits only the updated instructions file via [`record_touched`].
    pub record_commit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromoteResult {
    pub file_path: PathBuf,
    pub bullet: String,
    pub added: bool,
    pub commit: Option<String>,
}

#[derive(Debug)]
pub enum PromoteError {
    NotPerson,
    EmptyRule,
    BadTargetPath { path: String, reason: &'static str },
    SymlinkRefused(PathBuf),
    Io(io::Error),
    RecordFailed {
        message: String,
        /// Normalized relative path inside `repo_root` when this call wrote the file before committing failed.
        written_rel_path: Option<String>,
    },
}

impl fmt::Display for PromoteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PromoteError::NotPerson => {
                write!(
                    f,
                    "only a person may promote rulings to repository instructions"
                )
            }
            PromoteError::EmptyRule => write!(f, "rule text must not be empty"),
            PromoteError::BadTargetPath { path, reason } => {
                write!(f, "invalid target instructions path `{path}`: {reason}")
            }
            PromoteError::SymlinkRefused(path) => {
                write!(f, "refused to write through symlink `{}`", path.display())
            }
            PromoteError::Io(err) => write!(f, "{err}"),
            PromoteError::RecordFailed { message, .. } => f.write_str(message),
        }
    }
}

impl std::error::Error for PromoteError {}

/// Formats one concise bullet line for a promoted ruling.
pub fn format_rule_bullet(rule_text: &str, source_label: Option<&str>) -> String {
    let clean: String = rule_text.split_whitespace().collect::<Vec<_>>().join(" ");
    match source_label.map(str::trim).filter(|s| !s.is_empty()) {
        Some(src) => format!("- {clean} _(from {src})_"),
        None => format!("- {clean}"),
    }
}

/// Inserts `bullet` under [`RULINGS_HEADING`], creating the section if absent and skipping exact duplicates.
/// Returns `(updated_content, added)`.
pub fn merge_rule_into_markdown(existing: &str, bullet: &str) -> (String, bool) {
    if existing.lines().any(|line| line.trim() == bullet.trim()) {
        return (existing.to_string(), false);
    }

    if existing.trim().is_empty() {
        return (format!("{RULINGS_HEADING}\n\n{bullet}\n"), true);
    }

    let lines: Vec<&str> = existing.lines().collect();
    if let Some(heading_idx) = lines.iter().position(|line| line.trim() == RULINGS_HEADING) {
        // Insert before the next `## ` heading (or at EOF).
        let insert_at = lines
            .iter()
            .enumerate()
            .skip(heading_idx + 1)
            .find(|(_, line)| line.starts_with("## "))
            .map(|(i, _)| i)
            .unwrap_or(lines.len());
        let mut out: Vec<String> = lines[..insert_at]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
        out.push(bullet.to_string());
        if insert_at < lines.len() {
            out.push(String::new());
            out.extend(lines[insert_at..].iter().map(|s| (*s).to_string()));
        }
        let mut joined = out.join("\n");
        joined.push('\n');
        return (joined, true);
    }

    let trimmed = existing.trim_end_matches('\n');
    (
        format!("{trimmed}\n\n{RULINGS_HEADING}\n\n{bullet}\n"),
        true,
    )
}

fn validate_target_path(raw: &str) -> Result<PathBuf, PromoteError> {
    let rel = if raw.trim().is_empty() {
        "CLAUDE.md"
    } else {
        raw.trim()
    };
    if rel.contains('\0') {
        return Err(PromoteError::BadTargetPath {
            path: rel.to_string(),
            reason: "path must not contain NUL bytes",
        });
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err(PromoteError::BadTargetPath {
            path: rel.to_string(),
            reason: "path must be relative to the repository root",
        });
    }
    let mut normalized = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                if seg == ".git" {
                    return Err(PromoteError::BadTargetPath {
                        path: rel.to_string(),
                        reason: "path must not touch `.git`",
                    });
                }
                normalized.push(seg);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(PromoteError::BadTargetPath {
                    path: rel.to_string(),
                    reason: "path must not traverse parent directories",
                });
            }
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err(PromoteError::BadTargetPath {
            path: rel.to_string(),
            reason: "path must name a file",
        });
    }
    Ok(normalized)
}

/// Whether `HEAD`'s copy of `rel` holds `line`. Any failure to read it counts as not committed.
fn committed_has_line(root: &Path, rel: &str, line: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .arg("show")
        .arg(format!("HEAD:./{rel}"))
        .output()
        .is_ok_and(|out| {
            out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .any(|held| held.trim() == line.trim())
        })
}

/// Promotes a person-approved ruling into `req.target_rel_path` atomically.
pub fn promote_to_instructions(req: &PromoteRequest) -> Result<PromoteResult, PromoteError> {
    if req.actor != ActorKind::Person {
        return Err(PromoteError::NotPerson);
    }
    if req.rule_text.trim().is_empty() {
        return Err(PromoteError::EmptyRule);
    }
    let rel = validate_target_path(&req.target_rel_path)?;
    let full = req.repo_root.join(&rel);
    if let Ok(meta) = fs::symlink_metadata(&full)
        && meta.file_type().is_symlink()
    {
        return Err(PromoteError::SymlinkRefused(full));
    }
    // A linked folder on the way there would take the write out of the repository.
    if let Some(linked) = full
        .ancestors()
        .skip(1)
        .take_while(|dir| *dir != req.repo_root)
        .find(|dir| fs::symlink_metadata(dir).is_ok_and(|meta| meta.file_type().is_symlink()))
    {
        return Err(PromoteError::SymlinkRefused(linked.to_path_buf()));
    }

    let existing = match fs::read_to_string(&full) {
        Ok(content) => content,
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(PromoteError::Io(err)),
    };
    let bullet = format_rule_bullet(&req.rule_text, req.source_label.as_deref());
    let (updated, added) = merge_rule_into_markdown(&existing, &bullet);

    if added {
        let parent = full.parent().unwrap_or(&req.repo_root);
        let file_name = full.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
            PromoteError::BadTargetPath {
                path: req.target_rel_path.clone(),
                reason: "target filename must be valid UTF-8",
            }
        })?;
        fs::create_dir_all(parent).map_err(PromoteError::Io)?;
        write_atomically(parent, file_name, updated.as_bytes(), 0o644, |f| f)
            .map_err(|e| PromoteError::Io(io::Error::other(e.to_string())))?;
    }

    // Asked of `HEAD`, not of `added`: a save retried after a failed commit finds the rule already in the file.
    let mut commit = None;
    if req.record_commit {
        let rel_str = rel.to_string_lossy().into_owned();
        if !committed_has_line(&req.repo_root, &rel_str, &bullet) {
            let sha = record_touched(
                &req.repo_root,
                None,
                &[rel_str.clone()],
                "Promote owner review ruling to repository instructions",
            )
            .map_err(|e| PromoteError::RecordFailed {
                message: format!("the rule was written but not committed: {e}"),
                written_rel_path: added.then_some(rel_str),
            })?;
            commit = Some(sha);
        }
    }

    Ok(PromoteResult {
        file_path: full,
        bullet,
        added,
        commit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "collide-promote-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn formats_appends_deduplicates_and_enforces_person_only_actor() {
        let dir = TempDir::new();
        fs::write(
            dir.0.join("CLAUDE.md"),
            "# Repo Rules\n\nKeep core sans-IO.\n\n## Tests\nRun cargo test.\n",
        )
        .unwrap();

        // Agent actor is refused.
        let denied = promote_to_instructions(&PromoteRequest {
            repo_root: dir.0.clone(),
            target_rel_path: "CLAUDE.md".into(),
            rule_text: "Never add unwrap in production code".into(),
            source_label: Some("finding f-1".into()),
            actor: ActorKind::Agent,
            record_commit: false,
        })
        .unwrap_err();
        assert!(matches!(denied, PromoteError::NotPerson));

        // Traversal path is refused.
        let bad_path = promote_to_instructions(&PromoteRequest {
            repo_root: dir.0.clone(),
            target_rel_path: "../outside.md".into(),
            rule_text: "Rule".into(),
            source_label: None,
            actor: ActorKind::Person,
            record_commit: false,
        })
        .unwrap_err();
        assert!(matches!(bad_path, PromoteError::BadTargetPath { .. }));

        // Person promotion succeeds and appends under `## Review Rulings`.
        let first = promote_to_instructions(&PromoteRequest {
            repo_root: dir.0.clone(),
            target_rel_path: "CLAUDE.md".into(),
            rule_text: "Never add unwrap in production code.".into(),
            source_label: Some("finding f-1".into()),
            actor: ActorKind::Person,
            record_commit: false,
        })
        .unwrap();
        assert!(first.added);
        let text = fs::read_to_string(dir.0.join("CLAUDE.md")).unwrap();
        assert!(text.contains("## Review Rulings"));
        assert!(text.contains("- Never add unwrap in production code. _(from finding f-1)_"));

        // Duplicate promotion is a clean no-op.
        let dup = promote_to_instructions(&PromoteRequest {
            repo_root: dir.0.clone(),
            target_rel_path: "CLAUDE.md".into(),
            rule_text: "Never add unwrap in production code.".into(),
            source_label: Some("finding f-1".into()),
            actor: ActorKind::Person,
            record_commit: false,
        })
        .unwrap();
        assert!(!dup.added);
    }

    #[test]
    fn a_retried_save_does_not_succeed_until_the_rule_is_committed() {
        let dir = TempDir::new();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(&dir.0)
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {out:?}");
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "T"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["commit", "-q", "--allow-empty", "-m", "start"]);
        let request = PromoteRequest {
            repo_root: dir.0.clone(),
            target_rel_path: "CLAUDE.md".into(),
            rule_text: "Use tabs.".into(),
            source_label: None,
            actor: ActorKind::Person,
            record_commit: true,
        };
        let refused = || {
            assert!(matches!(
                promote_to_instructions(&request),
                Err(PromoteError::RecordFailed { .. })
            ));
        };

        // A rebase in progress: the first call writes the file, the second finds it already there.
        let rebase = dir.0.join(".git/rebase-merge");
        fs::create_dir(&rebase).unwrap();
        assert!(matches!(
            promote_to_instructions(&request),
            Err(PromoteError::RecordFailed {
                written_rel_path: Some(ref p),
                ..
            }) if p == "CLAUDE.md"
        ));
        assert!(matches!(
            promote_to_instructions(&request),
            Err(PromoteError::RecordFailed {
                written_rel_path: None,
                ..
            })
        ));
        fs::remove_dir(&rebase).unwrap();
        // An ignored file, which a plain `git status` does not show.
        fs::write(dir.0.join(".gitignore"), "CLAUDE.md\n").unwrap();
        refused();
        fs::remove_file(dir.0.join(".gitignore")).unwrap();

        assert!(promote_to_instructions(&request).unwrap().commit.is_some());
        // Already committed: success, and no second commit.
        assert_eq!(promote_to_instructions(&request).unwrap().commit, None);
    }
}
