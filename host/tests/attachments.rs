//! Chat file and picture attachments (`ts-0548-at`): copy-not-move staging, validation/refusals, and exact
//! `ReadGuard` scoping so the agent may read only what was sent and nothing else beside it.

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use collide_core::agent::{PermissionRequest, ToolKind};
use collide_core::owner::ChatAttachmentInput;
use collide_host::attachments::{
    MANIFEST_FILE, MAX_BATCH_BYTES, MAX_FILE_BYTES, MAX_IMAGE_BYTES, attachments_dir,
    check_attachment, format_note_with_attachments, read_allowed, remove_staged, stage_inputs,
};
use collide_host::adapters::claude::sandbox_settings::{read_allow, sandbox_settings};
use collide_host::os::fs::{canonicalize, symlink};
use collide_host::read_guard::{AttachmentGuard, ReadGuard};
use collide_host::sandbox_plan::{PlanInputs, build as build_plan, build_seatbelt_config};
use collide_core::guard_mode::GuardMode;
use collide_core::seatbelt::render_profile;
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
    // Searches over the attachments folder, its subdirectory, or the data dir are denied.
    assert!(guard.holds(&request(
        "Grep",
        json!({ "pattern": "x", "path": text(&attachments_dir(&rig.run_dir)) })
    )));
    assert!(guard.holds(&request("Grep", json!({ "pattern": "x", "path": text(staged_dir) }))));
    assert!(guard.holds(&request(
        "Glob",
        json!({ "pattern": format!("{}/*", text(&rig.base.join("data"))) })
    )));
    assert!(guard.holds(&request(
        "Glob",
        json!({ "pattern": format!("{}/*", text(&attachments_dir(&rig.run_dir))) })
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

#[test]
fn oversized_batch_is_refused_before_anything_is_staged() {
    let rig = Rig::new();
    let chunk_len = (MAX_BATCH_BYTES / 2 + 1) as usize;
    let first = rig.outside.join("part1.txt");
    let second = rig.outside.join("part2.txt");
    fs::write(&first, vec![b'a'; chunk_len]).unwrap();
    fs::write(&second, vec![b'b'; chunk_len]).unwrap();

    let err = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-batch",
        &[
            ChatAttachmentInput {
                name: "part1.txt".into(),
                mime_type: Some("text/plain".into()),
                path: Some(text(&first).into()),
                data_base64: None,
            },
            ChatAttachmentInput {
                name: "part2.txt".into(),
                mime_type: Some("text/plain".into()),
                path: Some(text(&second).into()),
                data_base64: None,
            },
        ],
    )
    .unwrap_err();
    assert!(err.contains("5.0 MB"), "got: {err}");
    assert!(read_allowed(&rig.run_dir).is_empty());
    assert!(!attachments_dir(&rig.run_dir).join("msg-batch").exists());
}

#[test]
fn attachments_dir_is_outside_run_dir_and_manifest_ignores_outside_paths() {
    let rig = Rig::new();
    let att_dir = attachments_dir(&rig.run_dir);
    assert!(!att_dir.starts_with(&rig.run_dir));
    assert!(att_dir.starts_with(rig.base.join("data")));

    let secret = rig.outside.join("secret.txt");
    fs::write(&secret, "top secret").unwrap();
    fs::create_dir_all(&att_dir).unwrap();
    fs::write(
        att_dir.join(MANIFEST_FILE),
        json!({ "allowed": [text(&secret)] }).to_string(),
    )
    .unwrap();
    assert!(read_allowed(&rig.run_dir).is_empty());
}

#[test]
fn sandbox_and_seatbelt_deny_attachments_dir_and_reallow_only_sent_files() {
    let rig = Rig::new();
    let git_dir = rig.base.join("repo/.git");
    let wt_git_dir = git_dir.join("worktrees/mine");
    let run_temp = rig.run_dir.join("tmp");
    let home = rig.base.join("home");
    let token = rig.base.join("data/run/token");
    let socket = rig.base.join("data/run/daemon.sock");
    for dir in [&wt_git_dir, &run_temp, &home, token.parent().unwrap()] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(&token, "tok").unwrap();

    let sent = rig.outside.join("allowed.txt");
    fs::write(&sent, "allowed-content").unwrap();
    let staged = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-sb",
        &[ChatAttachmentInput {
            name: "allowed.txt".into(),
            mime_type: Some("text/plain".into()),
            path: Some(text(&sent).into()),
            data_base64: None,
        }],
    )
    .unwrap();
    let allowed_path = &staged[0].path;
    let att_dir = attachments_dir(&rig.run_dir);
    let sibling = allowed_path.parent().unwrap().join("unsent.txt");
    fs::write(&sibling, "forbidden-sibling").unwrap();

    let plan = build_plan(&PlanInputs {
        mode: GuardMode::Contained,
        worktree: &rig.worktree,
        worktree_git_dir: &wt_git_dir,
        run_temp: &run_temp,
        toolchain_cache: None,
        write_paths: &[],
        hosts: &[],
        guard_hook: Path::new("/usr/bin/true"),
        daemon_socket: &socket,
        home: &home,
        data_dir: &rig.base.join("data"),
        workspaces_dir: &rig.base.join("data/workspaces"),
        run_dir: &rig.run_dir,
        token_file: &token,
    })
    .unwrap();

    // Claude sandbox settings: data_dir is denied, run_dir is allowed (and does NOT contain attachments_dir),
    // exact staged file IS allowed, attachments_dir itself is NOT allowed, and no static Read() rule blocks
    // dynamic mid-phase attachments.
    let kept = read_allow(&plan).unwrap();
    assert!(kept.contains(allowed_path));
    assert!(!kept.contains(&att_dir));
    assert!(!att_dir.starts_with(&plan.run_dir));
    let settings = sandbox_settings(&plan).unwrap();
    let deny_read = settings["sandbox"]["filesystem"]["denyRead"]
        .as_array()
        .unwrap();
    assert!(deny_read.iter().any(|v| v.as_str() == Some(text(&plan.data_dir))));
    let perm_deny = settings["permissions"]["deny"].as_array().unwrap();
    assert!(
        !perm_deny
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.contains("attachments"))),
        "static permissions.deny must not freeze-block attachments: {perm_deny:?}"
    );

    // Seatbelt profile: attachments_dir deny appears AFTER read_allows, followed by exact literal allow only.
    let sb = build_seatbelt_config(plan, Some(0), false).unwrap();
    let profile = render_profile(&sb).unwrap();
    let run_allow_rule = format!("(subpath \"{}\")", text(&rig.run_dir));
    let att_deny_rule = format!("(deny file-read* (subpath \"{}\"))", text(&att_dir));
    let file_allow_rule = format!("(literal \"{}\")", text(allowed_path));
    let run_allow_pos = profile.find(&run_allow_rule).unwrap();
    let att_deny_pos = profile.find(&att_deny_rule).unwrap();
    let file_allow_pos = profile.find(&file_allow_rule).unwrap();
    assert!(att_deny_pos > run_allow_pos);
    assert!(file_allow_pos > att_deny_pos);
    assert!(!profile.contains(text(&sibling)));

    // Kernel-level Seatbelt verification on macOS (Bash/subprocess cannot bypass AttachmentGuard).
    #[cfg(target_os = "macos")]
    {
        let probe = r#"
import errno, os, sys
att_dir, manifest, sibling, allowed = sys.argv[1:5]
def expect_denied(label, fn):
    try:
        fn()
    except OSError as e:
        assert e.errno in (errno.EPERM, errno.EACCES), f"{label}: unexpected errno {e.errno}"
        print(f"DENIED:{label}")
        return
    raise AssertionError(f"{label} unexpectedly succeeded!")
expect_denied("manifest", lambda: open(manifest).read())
expect_denied("list_dir", lambda: os.listdir(att_dir))
expect_denied("sibling", lambda: open(sibling).read())
assert open(allowed).read() == "allowed-content"
print("ALLOWED:sent")
"#;
        let bound = collide_core::seatbelt::bind_proxy_port(&profile, 1);
        let out = std::process::Command::new("/usr/bin/sandbox-exec")
            .args([
                "-p",
                &bound,
                "/usr/bin/python3",
                "-c",
                probe,
                text(&att_dir),
                text(&att_dir.join(MANIFEST_FILE)),
                text(&sibling),
                text(allowed_path),
            ])
            .output()
            .expect("run sandbox-exec probe");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "stdout={stdout}\nstderr={stderr}");
        assert!(stdout.contains("DENIED:manifest"));
        assert!(stdout.contains("DENIED:list_dir"));
        assert!(stdout.contains("DENIED:sibling"));
        assert!(stdout.contains("ALLOWED:sent"));
    }
}

#[test]
fn svg_with_image_svg_xml_mime_is_staged_as_text_and_nul_sniffed() {
    let rig = Rig::new();
    assert_eq!(
        check_attachment("icon.svg", Some("image/svg+xml"), 128).unwrap(),
        (
            "icon.svg".to_string(),
            collide_host::attachments::AttachmentKind::File,
            "image/svg+xml".to_string(),
        )
    );
    let good_svg = rig.outside.join("icon.svg");
    fs::write(&good_svg, "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>").unwrap();
    let staged_svg = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-svg-ok",
        &[ChatAttachmentInput {
            name: "icon.svg".into(),
            mime_type: Some("image/svg+xml".into()),
            path: Some(text(&good_svg).into()),
            data_base64: None,
        }],
    )
    .unwrap();
    assert_eq!(staged_svg.len(), 1);
    assert_eq!(
        staged_svg[0].kind,
        collide_host::attachments::AttachmentKind::File
    );
    assert_eq!(staged_svg[0].mime_type, "image/svg+xml");

    let binary_svg = rig.outside.join("fake.svg");
    fs::write(&binary_svg, b"<svg>\0</svg>").unwrap();
    assert!(
        stage_inputs(
            &rig.run_dir,
            Some(&rig.worktree),
            "msg-svg-bin",
            &[ChatAttachmentInput {
                name: "fake.svg".into(),
                mime_type: Some("image/svg+xml".into()),
                path: Some(text(&binary_svg).into()),
                data_base64: None,
            }]
        )
        .unwrap_err()
        .contains("binary")
    );
    assert!(
        stage_inputs(
            &rig.run_dir,
            Some(&rig.worktree),
            "msg-svg-bin-bytes",
            &[ChatAttachmentInput {
                name: "fake.svg".into(),
                mime_type: Some("image/svg+xml".into()),
                path: None,
                data_base64: Some(STANDARD.encode(b"<svg>\0</svg>")),
            }]
        )
        .unwrap_err()
        .contains("binary")
    );
}

#[test]
fn mid_phase_staging_keeps_sandbox_closed_and_guard_allows_only_exact_read() {
    let rig = Rig::new();
    let git_dir = rig.base.join("repo/.git");
    let wt_git_dir = git_dir.join("worktrees/mine");
    let run_temp = rig.run_dir.join("tmp");
    let home = rig.base.join("home");
    let token = rig.base.join("data/run/token");
    let socket = rig.base.join("data/run/daemon.sock");
    for dir in [&wt_git_dir, &run_temp, &home, token.parent().unwrap()] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(&token, "tok").unwrap();

    // Build launch snapshot settings and Seatbelt profile BEFORE any attachment is staged (mid-phase send).
    let plan = build_plan(&PlanInputs {
        mode: GuardMode::Contained,
        worktree: &rig.worktree,
        worktree_git_dir: &wt_git_dir,
        run_temp: &run_temp,
        toolchain_cache: None,
        write_paths: &[],
        hosts: &[],
        guard_hook: Path::new("/usr/bin/true"),
        daemon_socket: &socket,
        home: &home,
        data_dir: &rig.base.join("data"),
        workspaces_dir: &rig.base.join("data/workspaces"),
        run_dir: &rig.run_dir,
        token_file: &token,
    })
    .unwrap();
    let launch_allow_read = read_allow(&plan).unwrap();
    let launch_settings = sandbox_settings(&plan).unwrap();
    let sb = build_seatbelt_config(plan.clone(), Some(0), false).unwrap();
    let profile = render_profile(&sb).unwrap();

    // Now stage a mid-phase attachment outside the project.
    let sent = rig.outside.join("late.txt");
    let secret = rig.outside.join("secret.txt");
    let in_repo = rig.worktree.join("notes.md");
    fs::write(&sent, "mid-phase-content").unwrap();
    fs::write(&secret, "do-not-read").unwrap();
    fs::write(&in_repo, "in repo").unwrap();

    let staged = stage_inputs(
        &rig.run_dir,
        Some(&rig.worktree),
        "msg-mid",
        &[ChatAttachmentInput {
            name: "late.txt".into(),
            mime_type: Some("text/plain".into()),
            path: Some(text(&sent).into()),
            data_base64: None,
        }],
    )
    .unwrap();
    let allowed_path = &staged[0].path;
    let staged_dir = allowed_path.parent().unwrap();
    let att_dir = attachments_dir(&rig.run_dir);
    let sibling = staged_dir.join("unsent.txt");
    let escape = staged_dir.join("escape.txt");
    let wt_link = rig.worktree.join("sneaky.txt");
    fs::write(&sibling, "forbidden-sibling").unwrap();
    symlink(&secret, &escape).unwrap();
    symlink(&sibling, &wt_link).unwrap();

    // Note directs the agent to use the Read tool and never leaks the source directory.
    let note = format_note_with_attachments("Please inspect this", &staged);
    assert!(note.contains(text(allowed_path)));
    assert!(note.contains("Read tool"));
    assert!(!note.contains(text(&rig.outside)));

    // Launch-frozen settings never reopen attachments_dir or allow the mid-phase file in Bash/Seatbelt.
    assert!(!launch_allow_read.contains(&att_dir));
    assert!(!launch_allow_read.contains(allowed_path));
    let perm_allow = launch_settings["permissions"]["allow"].as_array().unwrap();
    assert!(!perm_allow.iter().any(|v| v.as_str().is_some_and(|s| s.contains("attachments"))));
    let perm_deny = launch_settings["permissions"]["deny"].as_array().unwrap();
    assert!(!perm_deny.iter().any(|v| v.as_str().is_some_and(|s| s.contains("attachments"))));
    assert!(!profile.contains(text(allowed_path)));
    assert!(!profile.contains(text(&sibling)));

    // Dynamic ReadGuard allows ONLY plain Read of the exact canonical attachment file.
    let guard = rig.guard();
    let exact_read = request("Read", json!({ "file_path": text(allowed_path) }));
    assert!(!guard.holds(&exact_read));
    assert!(guard.allows_exact_attachment(&exact_read));

    // In-project files are not auto-allowed as staged attachments.
    let repo_read = request("Read", json!({ "file_path": text(&in_repo) }));
    assert!(!guard.holds(&repo_read));
    assert!(!guard.allows_exact_attachment(&repo_read));

    // Mixed path keys, missing paths, and nonexistent `..` segments are never auto-allowed.
    assert!(!guard.allows_exact_attachment(&request(
        "Read",
        json!({ "file_path": text(allowed_path), "path": "/etc/hosts" })
    )));
    assert!(!guard.allows_exact_attachment(&request("Read", json!({}))));
    assert!(!guard.allows_exact_attachment(&request(
        "Read",
        json!({ "file_path": format!("{}/missing/../msg-mid/late.txt", text(&att_dir)) })
    )));

    // Sibling, manifest, directory, escaping symlink, worktree symlink, `..` traversal, searches, and writes stay held.
    for denied in [
        request("Read", json!({ "file_path": text(&sibling) })),
        request("Read", json!({ "file_path": text(&att_dir.join(MANIFEST_FILE)) })),
        request("Read", json!({ "file_path": text(staged_dir) })),
        request("Read", json!({ "file_path": text(&escape) })),
        request("Read", json!({ "file_path": text(&wt_link) })),
        request(
            "Read",
            json!({ "file_path": format!("{}/../msg-mid/unsent.txt", text(allowed_path)) }),
        ),
        request("Grep", json!({ "pattern": "mid", "path": text(staged_dir) })),
        request("Grep", json!({ "pattern": "mid", "path": text(&att_dir) })),
        request("Glob", json!({ "pattern": format!("{}/*", text(&att_dir)) })),
        request("Write", json!({ "file_path": text(allowed_path) })),
        request("Edit", json!({ "file_path": text(allowed_path) })),
        request("MultiEdit", json!({ "file_path": text(allowed_path) })),
        request("NotebookEdit", json!({ "notebook_path": text(allowed_path) })),
    ] {
        assert!(guard.holds(&denied), "expected denied: {denied:?}");
        assert!(
            !guard.allows_exact_attachment(&denied),
            "expected not auto-allowed: {denied:?}"
        );
    }

    // Kernel-level Seatbelt stays closed to the entire attachments folder (never reopened mid-phase).
    #[cfg(target_os = "macos")]
    {
        let probe = r#"
import errno, os, sys
att_dir, manifest, sibling, late = sys.argv[1:5]
for label, fn in [
    ("manifest", lambda: open(manifest).read()),
    ("list_dir", lambda: os.listdir(att_dir)),
    ("sibling", lambda: open(sibling).read()),
    ("late", lambda: open(late).read()),
]:
    try:
        fn()
    except OSError as e:
        assert e.errno in (errno.EPERM, errno.EACCES), f"{label}: unexpected errno {e.errno}"
        print(f"DENIED:{label}")
    else:
        raise AssertionError(f"{label} unexpectedly succeeded!")
"#;
        let bound = collide_core::seatbelt::bind_proxy_port(&profile, 1);
        let out = std::process::Command::new("/usr/bin/sandbox-exec")
            .args([
                "-p",
                &bound,
                "/usr/bin/python3",
                "-c",
                probe,
                text(&att_dir),
                text(&att_dir.join(MANIFEST_FILE)),
                text(&sibling),
                text(allowed_path),
            ])
            .output()
            .expect("run sandbox-exec probe");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "stdout={stdout}\nstderr={stderr}");
        for label in ["manifest", "list_dir", "sibling", "late"] {
            assert!(stdout.contains(&format!("DENIED:{label}")), "stdout={stdout}");
        }
    }
}
