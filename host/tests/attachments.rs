//! Chat file and picture attachments (`ts-0548-at`): copy-not-move staging, validation/refusals, and exact
//! `ReadGuard` scoping so the agent may read only what was sent and nothing else beside it.

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use collide_core::agent::{PermissionRequest, ToolKind};
use collide_core::owner::ChatAttachmentInput;
use collide_host::attachments::{
    MANIFEST_FILE, MAX_FILE_BYTES, MAX_IMAGE_BYTES, attachments_dir, check_attachment,
    format_note_with_attachments, read_allowed, remove_staged, stage_inputs,
};
use collide_host::os::fs::{canonicalize, symlink};
use collide_host::read_guard::{AttachmentGuard, ReadGuard};
use common::TempRoot;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

struct Rig {
    _root: TempRoot,
    base: PathBuf,
    run_dir: PathBuf,
    worktree: PathBuf,
    outside: PathBuf,
}

impl Rig {
    fn new() -> Self {
        let root = TempRoot::new();
        let base = canonicalize(root.path()).unwrap();
        let run_dir = base.join("data/runs/mine");
        let worktree = base.join("data/workspaces/mine");
        let outside = base.join("outside");
        for dir in [&run_dir, &worktree, &outside] {
            fs::create_dir_all(dir).unwrap();
        }
        Self {
            _root: root,
            base,
            run_dir,
            worktree,
            outside,
        }
    }

    fn guard(&self) -> ReadGuard {
        let att_dir = attachments_dir(&self.run_dir);
        let dir = collide_host::sandbox_plan::real_path(&att_dir).unwrap();
        ReadGuard {
            cwd: self.worktree.clone(),
            home: Some(self.base.join("home")),
            deny: vec![self.base.join("data"), self.base.join("home/.ssh")],
            keep: vec![self.worktree.clone(), self.run_dir.clone()],
            sessions: Vec::new(),
            attachments: Some(AttachmentGuard {
                dir,
                allowed: read_allowed(&self.run_dir),
            }),
        }
    }
}

fn request(tool: &str, input: Value) -> PermissionRequest {
    PermissionRequest {
        id: "req-1".into(),
        tool_call_id: "call-1".into(),
        tool: Some(tool.into()),
        kind: ToolKind::Read,
        input: Some(input),
        reason: None,
        reason_type: None,
        paths: Vec::new(),
        options: Vec::new(),
    }
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn outside_file_is_copied_not_moved_and_only_that_file_is_readable() {
    let rig = Rig::new();
    let sent = rig.outside.join("shot.png");
    let sibling = rig.outside.join("secret-sibling.txt");
    let png_bytes = b"\x89PNG\r\n\x1a\nfake-image";
    fs::write(&sent, png_bytes).unwrap();
    fs::write(&sibling, "do not read me").unwrap();

    let staged = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-1",
        &[ChatAttachmentInput {
            name: "shot.png".into(),
            mime_type: Some("image/png".into()),
            path: Some(text(&sent).into()),
            data_base64: None,
        }],
    )
    .unwrap();

    assert_eq!(staged.len(), 1);
    let item = &staged[0];
    assert!(item.copied);
    assert_eq!(item.name, "shot.png");
    assert_ne!(item.path, sent);
    // Original file stays untouched (copied, not moved).
    assert_eq!(fs::read(&sent).unwrap(), png_bytes);
    // Copied file has the exact bytes.
    assert_eq!(fs::read(&item.path).unwrap(), png_bytes);
    // Sibling was NOT copied beside it.
    let staged_dir = item.path.parent().unwrap();
    assert!(!staged_dir.join("secret-sibling.txt").exists());
    // Formatted note mentions only the staged path, never the original folder.
    let note = format_note_with_attachments("What is wrong here?", &staged);
    assert!(note.contains(text(&item.path)));
    assert!(!note.contains(text(&rig.outside)));

    // Plant an unsent sibling inside the staged directory to prove ReadGuard denies it.
    let staged_sibling = staged_dir.join("unsent.txt");
    fs::write(&staged_sibling, "nope").unwrap();

    // Plant a symlink inside the staged dir pointing outside the attachments dir.
    let escape = staged_dir.join("escape.txt");
    symlink(&sibling, &escape).unwrap();

    // Plant a symlink inside the worktree pointing to the unsent sibling.
    let worktree_link = rig.worktree.join("sneaky.txt");
    symlink(&staged_sibling, &worktree_link).unwrap();

    let guard = rig.guard();
    // Exact sent file may be read.
    assert!(!guard.holds(&request("Read", json!({ "file_path": text(&item.path) }))));
    // Everything else beside it is denied.
    assert!(guard.holds(&request("Read", json!({ "file_path": text(&staged_sibling) }))));
    assert!(guard.holds(&request(
        "Read",
        json!({ "file_path": text(&attachments_dir(&rig.run_dir).join(MANIFEST_FILE)) })
    )));
    assert!(guard.holds(&request("Read", json!({ "file_path": text(staged_dir) }))));
    assert!(guard.holds(&request("Read", json!({ "file_path": text(&escape) }))));
    assert!(guard.holds(&request("Read", json!({ "file_path": text(&worktree_link) }))));
    assert!(guard.holds(&request(
        "Read",
        json!({ "file_path": format!("{}/../msg-1/unsent.txt", text(&item.path)) })
    )));
    // Searches over the attachments folder, its subdirectory, or the run dir are denied.
    assert!(guard.holds(&request(
        "Grep",
        json!({ "pattern": "x", "path": text(&attachments_dir(&rig.run_dir)) })
    )));
    assert!(guard.holds(&request("Grep", json!({ "pattern": "x", "path": text(staged_dir) }))));
    assert!(guard.holds(&request(
        "Glob",
        json!({ "pattern": format!("{}/*", text(&rig.run_dir)) })
    )));
    // Agent may only read the sent file, never write or edit it.
    for tool in ["Write", "Edit", "MultiEdit", "NotebookEdit"] {
        let key = if tool == "NotebookEdit" {
            "notebook_path"
        } else {
            "file_path"
        };
        assert!(
            guard.holds(&request(tool, json!({ key: text(&item.path) }))),
            "{tool} should be held on an attached file"
        );
    }
}

#[test]
fn inside_project_file_is_not_copied() {
    let rig = Rig::new();
    let in_repo = rig.worktree.join("notes.md");
    fs::write(&in_repo, "# notes\n").unwrap();

    let staged = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-2",
        &[ChatAttachmentInput {
            name: "notes.md".into(),
            mime_type: Some("text/markdown".into()),
            path: Some(text(&in_repo).into()),
            data_base64: None,
        }],
    )
    .unwrap();

    assert_eq!(staged.len(), 1);
    assert!(!staged[0].copied);
    assert_eq!(staged[0].path, in_repo);
    assert!(read_allowed(&rig.run_dir).is_empty());
    assert!(!rig.guard().holds(&request("Read", json!({ "file_path": text(&in_repo) }))));
}

#[test]
fn inline_bytes_are_staged_deduplicated_and_removed_on_failure() {
    let rig = Rig::new();
    let data = STANDARD.encode(b"hello log");
    let staged = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-3",
        &[
            ChatAttachmentInput {
                name: "error.log".into(),
                mime_type: Some("text/plain".into()),
                path: None,
                data_base64: Some(data.clone()),
            },
            ChatAttachmentInput {
                name: "error.log".into(),
                mime_type: Some("text/plain".into()),
                path: None,
                data_base64: Some(data),
            },
        ],
    )
    .unwrap();

    assert_eq!(staged.len(), 2);
    assert_ne!(staged[0].path, staged[1].path);
    assert!(staged[1].path.ends_with("error-2.log"));
    let guard = rig.guard();
    for item in &staged {
        assert!(!guard.holds(&request("Read", json!({ "file_path": text(&item.path) }))));
    }

    // Cleaning up after a failed send removes both files and their allowlist entries.
    remove_staged(&rig.run_dir, "msg-3", &staged);
    assert!(read_allowed(&rig.run_dir).is_empty());
    assert!(!staged[0].path.exists());
    let guard_after = rig.guard();
    assert!(guard_after.holds(&request("Read", json!({ "file_path": text(&staged[0].path) }))));
}

#[test]
fn refused_files_fail_before_anything_is_staged() {
    let rig = Rig::new();
    let folder = rig.outside.join("subdir");
    fs::create_dir_all(&folder).unwrap();
    let binary_txt = rig.outside.join("fake.txt");
    fs::write(&binary_txt, b"abc\0def").unwrap();
    let valid = rig.outside.join("good.txt");
    fs::write(&valid, "fine").unwrap();

    // Unsupported MIME type, unknown extension, oversized picture, oversized file, bad names.
    assert!(check_attachment("clip.mp4", Some("video/mp4"), 10).is_err());
    assert!(check_attachment("archive.zip", Some("application/zip"), 10).is_err());
    assert!(check_attachment("app.exe", None, 10).is_err());
    assert!(check_attachment("big.png", Some("image/png"), MAX_IMAGE_BYTES + 1).is_err());
    assert!(check_attachment("big.txt", Some("text/plain"), MAX_FILE_BYTES + 1).is_err());
    assert!(check_attachment("..", Some("text/plain"), 10).is_err());
    assert!(check_attachment("   ", Some("text/plain"), 10).is_err());

    // Folder refused.
    assert!(
        stage_inputs(
            &rig.run_dir,
            Some(&rig.worktree),
            "msg-4",
            &[ChatAttachmentInput {
                name: "subdir".into(),
                mime_type: None,
                path: Some(text(&folder).into()),
                data_base64: None,
            }]
        )
        .unwrap_err()
        .contains("folders")
    );

    // Binary content disguised as .txt refused.
    assert!(
        stage_inputs(
            &rig.run_dir,
            Some(&rig.worktree),
            "msg-5",
            &[ChatAttachmentInput {
                name: "fake.txt".into(),
                mime_type: Some("text/plain".into()),
                path: Some(text(&binary_txt).into()),
                data_base64: None,
            }]
        )
        .unwrap_err()
        .contains("binary")
    );

    // A batch with one valid and one refused file stages nothing at all.
    let err = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-6",
        &[
            ChatAttachmentInput {
                name: "good.txt".into(),
                mime_type: Some("text/plain".into()),
                path: Some(text(&valid).into()),
                data_base64: None,
            },
            ChatAttachmentInput {
                name: "movie.mp4".into(),
                mime_type: Some("video/mp4".into()),
                path: None,
                data_base64: Some(STANDARD.encode(b"nope")),
            },
        ],
    )
    .unwrap_err();
    assert!(err.contains("movie.mp4"));
    assert!(read_allowed(&rig.run_dir).is_empty());
    assert!(!attachments_dir(&rig.run_dir).join("msg-6").exists());
}
