//! Chat file and picture attachments (`ts-0548-at`): validation, copy-not-move staging into the run's private
//! `attachments/` folder (outside `run_dir` so `allowRead` on `run_dir` never exposes it), and the exact allowlist
//! that [`crate::read_guard::ReadGuard`] and the sandbox enforce.
//!
//! Files outside the project are **copied** into `<data_dir>/attachments/<run_id>/<message_id>/<safe_name>`, never
//! moved, so the original stays where the person left it and nothing beside it is copied or granted. Files already
//! inside the project (and outside `.git`) are referenced in place without copying.

use crate::atomic_write::write_atomically;
use crate::os::fs::{DirBuilderExt, canonicalize};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use collide_core::owner::ChatAttachmentInput;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, DirBuilder, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Folder under `<data_dir>` holding staged chat attachments per run (outside `run_dir`).
pub const ATTACHMENTS_DIR: &str = "attachments";

/// JSON file inside the run's attachments folder listing the exact canonical paths the agent may read.
pub const MANIFEST_FILE: &str = "allowed.json";

/// Maximum size of one attached picture (5 MiB, matching Claude's image limit and fitting inside the daemon's
/// 8 MiB `MAX_MESSAGE_BYTES` RPC line after base64 encoding).
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;

/// Maximum size of one attached file (5 MiB, so inline base64 fits inside the daemon's 8 MiB RPC line limit).
pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// Maximum combined raw byte size of all attachments in one chat message (5 MiB, leaving headroom for base64
/// expansion and JSON-RPC framing within `MAX_MESSAGE_BYTES`).
pub const MAX_BATCH_BYTES: u64 = 5 * 1024 * 1024;

/// How many leading bytes of a text file are inspected for NUL bytes.
const BINARY_SNIFF_BYTES: usize = 8 * 1024;

/// Maximum length of a sanitized filename, in bytes.
const MAX_NAME_BYTES: usize = 200;

/// Kind of attachment the agent can take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentKind {
    Image,
    File,
}

impl AttachmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AttachmentKind::Image => "image",
            AttachmentKind::File => "file",
        }
    }
}

/// One attachment accepted and staged for the agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedAttachment {
    pub name: String,
    pub path: PathBuf,
    pub kind: AttachmentKind,
    pub mime_type: String,
    pub bytes: u64,
    /// True when bytes were copied/written into `<run_dir>/attachments/`.
    pub copied: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct AllowedManifest {
    allowed: Vec<String>,
}

/// The run's staged attachments folder (`<data_dir>/attachments/<run_id>` when `run_dir` is under `runs/`, or a
/// sibling `<name>.attachments` folder otherwise), always outside `run_dir` so sandbox read-allows on `run_dir` do
/// not expose `allowed.json`, directory listings, or non-allowlisted files.
pub fn attachments_dir(run_dir: &Path) -> PathBuf {
    if let (Some(run_id), Some(runs_dir)) = (run_dir.file_name(), run_dir.parent())
        && runs_dir.file_name() == Some(std::ffi::OsStr::new("runs"))
        && let Some(data_dir) = runs_dir.parent()
    {
        return data_dir.join(ATTACHMENTS_DIR).join(run_id);
    }
    match (run_dir.file_name(), run_dir.parent()) {
        (Some(name), Some(parent)) => {
            let mut sibling = name.to_os_string();
            sibling.push(".attachments");
            parent.join(sibling)
        }
        _ => run_dir.join(ATTACHMENTS_DIR),
    }
}

/// Formats bytes concisely for human-facing refusal messages.
pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        let kb = bytes as f64 / 1024.0;
        if kb >= 10.0 {
            format!("{} KB", kb.round() as u64)
        } else {
            format!("{kb:.1} KB")
        }
    } else {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        format!("{mb:.1} MB")
    }
}

const IMAGE_MIMES: [(&str, &str); 4] = [
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
];

const TEXT_MIMES: [&str; 13] = [
    "application/json",
    "application/xml",
    "application/yaml",
    "application/x-yaml",
    "application/toml",
    "application/javascript",
    "application/typescript",
    "application/x-sh",
    "application/sql",
    "application/graphql",
    "application/x-ndjson",
    "application/x-www-form-urlencoded",
    "image/svg+xml",
];

const TEXT_EXTENSIONS: [&str; 65] = [
    "txt", "md", "markdown", "csv", "tsv", "log", "json", "jsonl", "ndjson", "yaml", "yml",
    "toml", "xml", "html", "htm", "css", "scss", "sass", "less", "js", "mjs", "cjs", "jsx", "ts",
    "mts", "cts", "tsx", "rs", "py", "go", "java", "kt", "kts", "c", "h", "cpp", "hpp", "cc",
    "hh", "cs", "rb", "php", "sh", "bash", "zsh", "fish", "sql", "graphql", "gql", "svg", "ini",
    "cfg", "conf", "diff", "patch", "env", "lock", "mod", "sum", "proto", "prisma", "vue",
    "svelte", "astro", "properties",
];

const MORE_TEXT_EXTENSIONS: [&str; 18] = [
    "lua", "zig", "swift", "m", "mm", "r", "ex", "exs", "erl", "hs", "ml", "mli", "clj", "cljs",
    "el", "vim", "nix", "tf",
];

const BARE_TEXT_NAMES: [&str; 12] = [
    "dockerfile",
    "makefile",
    "readme",
    "license",
    "changelog",
    "procfile",
    "justfile",
    "vagrantfile",
    "gemfile",
    "rakefile",
    ".gitignore",
    ".editorconfig",
];

fn extension_of(name: &str) -> Option<String> {
    let (_, ext) = name.rsplit_once('.')?;
    if ext.is_empty() || name.starts_with('.') && name.matches('.').count() == 1 {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

fn is_text_extension(ext: &str) -> bool {
    TEXT_EXTENSIONS.contains(&ext) || MORE_TEXT_EXTENSIONS.contains(&ext)
}

fn is_bare_text_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    BARE_TEXT_NAMES.contains(&lower.as_str()) || lower.ends_with(".example")
}

/// Strips any directory components and validates that `raw` is a safe single filename.
pub fn sanitize_name(raw: &str) -> Result<String, String> {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    if base.is_empty() || base == "." || base == ".." {
        return Err(format!("the file name `{raw}` is not valid"));
    }
    if base.len() > MAX_NAME_BYTES {
        return Err(format!("the file name `{base}` is too long"));
    }
    if base.chars().any(|c| c.is_control() || c == '\0') {
        return Err(format!("the file name `{base}` contains control characters"));
    }
    Ok(base.to_string())
}

fn validate_message_id(message_id: &str) -> Result<(), String> {
    if message_id.is_empty()
        || message_id.len() > 128
        || !message_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("invalid attachment message id `{message_id}`"));
    }
    Ok(())
}

/// Checks whether a file with the given name, optional MIME type, and byte size may be sent to the agent.
/// Returns `(safe_name, kind, normalized_mime_type)`.
pub fn check_attachment(
    name: &str,
    mime_type: Option<&str>,
    size: u64,
) -> Result<(String, AttachmentKind, String), String> {
    let safe_name = sanitize_name(name)?;
    let raw_mime = mime_type
        .map(|m| m.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .unwrap_or_default();
    let ext = extension_of(&safe_name);

    let (kind, normalized_mime) = classify(&safe_name, &raw_mime, ext.as_deref())?;

    let limit = match kind {
        AttachmentKind::Image => MAX_IMAGE_BYTES,
        AttachmentKind::File => MAX_FILE_BYTES,
    };
    if size > limit {
        let what = match kind {
            AttachmentKind::Image => "pictures",
            AttachmentKind::File => "files",
        };
        return Err(format!(
            "\"{safe_name}\" is {}, which is over the {} limit for {what}",
            format_bytes(size),
            format_bytes(limit)
        ));
    }

    Ok((safe_name, kind, normalized_mime))
}

fn classify(
    safe_name: &str,
    mime: &str,
    ext: Option<&str>,
) -> Result<(AttachmentKind, String), String> {
    // Explicit MIME type takes precedence when specific.
    if !mime.is_empty() && mime != "application/octet-stream" {
        if IMAGE_MIMES.iter().any(|(m, _)| *m == mime) {
            return Ok((AttachmentKind::Image, mime.to_string()));
        }
        if mime == "application/pdf" {
            return Ok((AttachmentKind::File, "application/pdf".to_string()));
        }
        if mime.starts_with("text/") || TEXT_MIMES.contains(&mime) {
            return Ok((AttachmentKind::File, mime.to_string()));
        }
        return Err(format!(
            "the agent cannot read \"{safe_name}\" ({mime}); send a picture (PNG, JPEG, GIF, WebP), a PDF, or a text file"
        ));
    }

    // Empty or generic octet-stream MIME: decide from extension or known bare text filename.
    match ext {
        Some("png") => Ok((AttachmentKind::Image, "image/png".to_string())),
        Some("jpg" | "jpeg") => Ok((AttachmentKind::Image, "image/jpeg".to_string())),
        Some("gif") => Ok((AttachmentKind::Image, "image/gif".to_string())),
        Some("webp") => Ok((AttachmentKind::Image, "image/webp".to_string())),
        Some("pdf") => Ok((AttachmentKind::File, "application/pdf".to_string())),
        Some(other) if is_text_extension(other) => {
            Ok((AttachmentKind::File, "text/plain".to_string()))
        }
        None if is_bare_text_name(safe_name) => {
            Ok((AttachmentKind::File, "text/plain".to_string()))
        }
        _ => Err(format!(
            "the agent cannot read \"{safe_name}\" (unsupported file type); send a picture (PNG, JPEG, GIF, WebP), a PDF, or a text file"
        )),
    }
}

fn check_not_binary_text(
    safe_name: &str,
    kind: AttachmentKind,
    mime: &str,
    bytes: &[u8],
) -> Result<(), String> {
    if kind == AttachmentKind::Image || mime == "application/pdf" {
        return Ok(());
    }
    let sample_len = bytes.len().min(BINARY_SNIFF_BYTES);
    if bytes[..sample_len].contains(&0) {
        return Err(format!(
            "the agent cannot read \"{safe_name}\": it looks like a binary file, not plain text"
        ));
    }
    Ok(())
}

fn unique_name(name: &str, used: &mut HashSet<String>) -> String {
    if used.insert(name.to_ascii_lowercase()) {
        return name.to_string();
    }
    let (stem, dot_ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let mut n = 2usize;
    loop {
        let candidate = format!("{stem}-{n}{dot_ext}");
        if used.insert(candidate.to_ascii_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|error| format!("creating {}: {error}", dir.display()))
}

fn read_manifest(run_dir: &Path) -> AllowedManifest {
    let path = attachments_dir(run_dir).join(MANIFEST_FILE);
    let Ok(bytes) = fs::read(&path) else {
        return AllowedManifest::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn write_manifest(run_dir: &Path, manifest: &AllowedManifest) -> Result<(), String> {
    let dir = attachments_dir(run_dir);
    ensure_private_dir(&dir)?;
    let bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|error| format!("serializing attachment allowlist: {error}"))?;
    write_atomically(&dir, MANIFEST_FILE, &bytes, 0o600, |file| file)
        .map_err(|error| format!("writing attachment allowlist: {error}"))
}

/// Returns the exact canonical paths inside the run's attachments folder that the agent is allowed to read.
/// Entries outside the attachments folder are ignored even if the manifest is modified.
pub fn read_allowed(run_dir: &Path) -> Vec<PathBuf> {
    let dir = attachments_dir(run_dir);
    let Ok(real_dir) = crate::sandbox_plan::real_path(&dir) else {
        return Vec::new();
    };
    read_manifest(run_dir)
        .allowed
        .into_iter()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.starts_with(&real_dir))
        .collect()
}

fn record_allowed(run_dir: &Path, paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut manifest = read_manifest(run_dir);
    let mut seen: HashSet<String> = manifest.allowed.iter().cloned().collect();
    for path in paths {
        let text = path.to_string_lossy().to_string();
        if seen.insert(text.clone()) {
            manifest.allowed.push(text);
        }
    }
    write_manifest(run_dir, &manifest)
}

/// Removes staged files from a failed send so they neither linger on disk nor remain allowed.
pub fn remove_staged(run_dir: &Path, message_id: &str, staged: &[StagedAttachment]) {
    let copied: HashSet<String> = staged
        .iter()
        .filter(|item| item.copied)
        .map(|item| item.path.to_string_lossy().to_string())
        .collect();
    if !copied.is_empty() {
        let mut manifest = read_manifest(run_dir);
        let before = manifest.allowed.len();
        manifest.allowed.retain(|entry| !copied.contains(entry));
        if manifest.allowed.len() != before {
            let _ = write_manifest(run_dir, &manifest);
        }
    }
    if validate_message_id(message_id).is_ok() {
        let message_dir = attachments_dir(run_dir).join(message_id);
        let _ = fs::remove_dir_all(message_dir);
    }
}

enum Prepared {
    InProject {
        name: String,
        path: PathBuf,
        kind: AttachmentKind,
        mime_type: String,
        bytes: u64,
    },
    ToCopy {
        name: String,
        kind: AttachmentKind,
        mime_type: String,
        bytes: Vec<u8>,
    },
}

fn prepare_path(
    worktree: Option<&Path>,
    raw_name: &str,
    source: &Path,
    mime_type: Option<&str>,
) -> Result<Prepared, String> {
    let meta = fs::symlink_metadata(source).map_err(|error| {
        format!("cannot read \"{}\": {error}", source.display())
    })?;
    if meta.is_dir() {
        return Err(format!("cannot attach \"{}\": folders cannot be sent", raw_name));
    }
    let real = canonicalize(source).map_err(|error| {
        format!("cannot resolve \"{}\": {error}", source.display())
    })?;
    let real_meta = fs::metadata(&real).map_err(|error| {
        format!("cannot read \"{}\": {error}", source.display())
    })?;
    if real_meta.is_dir() {
        return Err(format!("cannot attach \"{raw_name}\": folders cannot be sent"));
    }
    if !real_meta.is_file() {
        return Err(format!(
            "cannot attach \"{raw_name}\": only regular files can be sent"
        ));
    }

    let name_hint = if raw_name.trim().is_empty() {
        source
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(raw_name)
    } else {
        raw_name
    };
    let (safe_name, kind, mime) = check_attachment(name_hint, mime_type, real_meta.len())?;

    let limit = match kind {
        AttachmentKind::Image => MAX_IMAGE_BYTES,
        AttachmentKind::File => MAX_FILE_BYTES,
    };
    let file = File::open(&real).map_err(|error| format!("opening \"{safe_name}\": {error}"))?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("reading \"{safe_name}\": {error}"))?;
    if bytes.len() as u64 > limit {
        let what = match kind {
            AttachmentKind::Image => "pictures",
            AttachmentKind::File => "files",
        };
        return Err(format!(
            "\"{safe_name}\" is over the {} limit for {what}",
            format_bytes(limit)
        ));
    }
    check_not_binary_text(&safe_name, kind, &mime, &bytes)?;

    if let Some(wt) = worktree
        && let Ok(real_wt) = canonicalize(wt)
        && real.starts_with(&real_wt)
        && !real.starts_with(real_wt.join(".git"))
    {
        return Ok(Prepared::InProject {
            name: safe_name,
            path: real,
            kind,
            mime_type: mime,
            bytes: bytes.len() as u64,
        });
    }

    Ok(Prepared::ToCopy {
        name: safe_name,
        kind,
        mime_type: mime,
        bytes,
    })
}

fn prepare_bytes(
    name: &str,
    mime_type: Option<&str>,
    data_base64: &str,
) -> Result<Prepared, String> {
    let bytes = STANDARD
        .decode(data_base64.trim())
        .map_err(|error| format!("cannot decode \"{name}\": {error}"))?;
    let (safe_name, kind, mime) = check_attachment(name, mime_type, bytes.len() as u64)?;
    check_not_binary_text(&safe_name, kind, &mime, &bytes)?;
    Ok(Prepared::ToCopy {
        name: safe_name,
        kind,
        mime_type: mime,
        bytes,
    })
}

/// Validates and stages all attachments for one chat message.
///
/// Every attachment is validated before any file is written or allowed, so one refused file refuses the whole batch
/// cleanly with the reason. Files outside `worktree` (and inline bytes) are copied/written into
/// `<run_dir>/attachments/<message_id>/` and recorded in `<run_dir>/attachments/allowed.json`.
pub fn stage_inputs(
    run_dir: &Path,
    worktree: Option<&Path>,
    message_id: &str,
    inputs: &[ChatAttachmentInput],
) -> Result<Vec<StagedAttachment>, String> {
    if inputs.is_empty() {
        return Ok(Vec::new());
    }
    validate_message_id(message_id)?;

    // Validate and read every attachment before touching the destination directory or manifest.
    let mut prepared = Vec::with_capacity(inputs.len());
    let mut total_bytes: u64 = 0;
    for input in inputs {
        let item = match (&input.path, &input.data_base64) {
            (Some(path), None) => prepare_path(
                worktree,
                &input.name,
                Path::new(path),
                input.mime_type.as_deref(),
            )?,
            (None, Some(data_base64)) => {
                prepare_bytes(&input.name, input.mime_type.as_deref(), data_base64)?
            }
            (Some(_), Some(_)) => {
                return Err(format!(
                    "attachment \"{}\" must provide either a path or data, not both",
                    input.name
                ));
            }
            (None, None) => {
                return Err(format!(
                    "attachment \"{}\" has neither a path nor data",
                    input.name
                ));
            }
        };
        let item_bytes = match &item {
            Prepared::InProject { bytes, .. } => *bytes,
            Prepared::ToCopy { bytes, .. } => bytes.len() as u64,
        };
        total_bytes = total_bytes.saturating_add(item_bytes);
        if total_bytes > MAX_BATCH_BYTES {
            return Err(format!(
                "the attached files total {}, which is over the {} limit for one message",
                format_bytes(total_bytes),
                format_bytes(MAX_BATCH_BYTES)
            ));
        }
        prepared.push(item);
    }

    let message_dir = attachments_dir(run_dir).join(message_id);
    let mut used = HashSet::new();
    let mut staged = Vec::with_capacity(prepared.len());
    let mut newly_allowed = Vec::new();
    let mut made_dir = false;

    let write_result = (|| -> Result<(), String> {
        for item in prepared {
            match item {
                Prepared::InProject {
                    name,
                    path,
                    kind,
                    mime_type,
                    bytes,
                } => {
                    staged.push(StagedAttachment {
                        name,
                        path,
                        kind,
                        mime_type,
                        bytes,
                        copied: false,
                    });
                }
                Prepared::ToCopy {
                    name,
                    kind,
                    mime_type,
                    bytes,
                } => {
                    if !made_dir {
                        ensure_private_dir(&message_dir)?;
                        made_dir = true;
                    }
                    let file_name = unique_name(&name, &mut used);
                    write_atomically(&message_dir, &file_name, &bytes, 0o600, |file| file)
                        .map_err(|error| format!("copying \"{name}\": {error}"))?;
                    let dest = canonicalize(message_dir.join(&file_name))
                        .unwrap_or_else(|_| message_dir.join(&file_name));
                    newly_allowed.push(dest.clone());
                    staged.push(StagedAttachment {
                        name,
                        path: dest,
                        kind,
                        mime_type,
                        bytes: bytes.len() as u64,
                        copied: true,
                    });
                }
            }
        }
        record_allowed(run_dir, &newly_allowed)
    })();

    if let Err(error) = write_result {
        remove_staged(run_dir, message_id, &staged);
        return Err(error);
    }

    Ok(staged)
}

/// Formats a chat message with its staged attachments listed explicitly by name, kind, and readable path.
/// When any attachment was copied into the run's private attachments folder, the note instructs the agent to open
/// it with the `Read` tool because shell/Bash access to staged attachments stays restricted.
pub fn format_note_with_attachments(note: &str, staged: &[StagedAttachment]) -> String {
    if staged.is_empty() {
        return note.to_string();
    }
    let mut lines = Vec::with_capacity(staged.len() + 1);
    let has_copied = staged.iter().any(|item| item.copied);
    let heading = if has_copied {
        "Attached files (open copied attachments with the Read tool; shell/Bash access to staged attachments is restricted):"
    } else {
        "Attached files:"
    };
    lines.push(heading.to_string());
    for item in staged {
        lines.push(format!(
            "- {} ({}): {}",
            item.name,
            item.kind.as_str(),
            item.path.display()
        ));
    }
    let header = lines.join("\n");
    let body = note.trim();
    if body.is_empty() {
        header
    } else {
        format!("{header}\n\n{body}")
    }
}
