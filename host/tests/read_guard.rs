//! The read-deny list for the file tools, without a daemon (ts-0265-kd): which request a [`ReadGuard`] holds. The
//! folders and links are made in a temp root, and nothing here reads the owner's files.

mod common;

use collide_core::agent::{PermissionRequest, ToolKind};
use collide_host::read_guard::ReadGuard;
use common::TempRoot;
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

/// A data folder with another run's file, a worktree the run keeps and a home, under a root. The rows are the data
/// folder and the home's `.ssh`; the run keeps its worktree and its own folder.
struct Rig {
    root: TempRoot,
    guard: ReadGuard,
}

impl Rig {
    fn new() -> Rig {
        let root = TempRoot::new();
        let base = fs::canonicalize(root.path()).unwrap();
        for folder in [
            "data/runs/mine",
            "data/runs/other",
            "data/workspaces/mine",
            "home/.ssh",
        ] {
            fs::create_dir_all(base.join(folder)).unwrap();
        }
        fs::write(base.join("data/runs/other/token"), "t").unwrap();
        fs::write(base.join("data/runs/mine/token"), "t").unwrap();
        fs::write(base.join("home/.ssh/id"), "k").unwrap();
        let guard = ReadGuard {
            cwd: base.join("data/workspaces/mine"),
            home: Some(base.join("home")),
            deny: vec![base.join("data"), base.join("home/.ssh")],
            keep: vec![
                base.join("data/workspaces/mine"),
                base.join("data/runs/mine"),
            ],
        };
        Rig { root, guard }
    }

    fn at(&self, below: &str) -> PathBuf {
        fs::canonicalize(self.root.path()).unwrap().join(below)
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
fn a_path_under_a_row_and_under_no_kept_path_is_held() {
    let rig = Rig::new();
    let other = rig.at("data/runs/other/token");
    assert!(
        rig.guard
            .holds(&request("Read", json!({"file_path": text(&other)})))
    );
}

#[test]
fn a_path_under_a_kept_path_is_not_held() {
    let rig = Rig::new();
    let own = rig.at("data/runs/mine/token");
    assert!(
        !rig.guard
            .holds(&request("Read", json!({"file_path": text(&own)})))
    );
}

#[test]
fn a_path_under_no_row_is_not_held() {
    let rig = Rig::new();
    assert!(
        !rig.guard
            .holds(&request("Read", json!({"file_path": "/etc/hosts"})))
    );
}

#[test]
fn a_path_that_does_not_exist_yet_is_held_by_the_part_that_does() {
    let rig = Rig::new();
    let new = rig.at("data/runs/other/new/deeper/file");
    assert!(rig.guard.holds(&request(
        "Write",
        json!({"file_path": text(&new), "content": "x"})
    )));
}

#[test]
fn a_relative_path_is_relative_to_the_working_folder() {
    let rig = Rig::new();
    let out = request("Read", json!({"file_path": "../../runs/other/token"}));
    assert!(rig.guard.holds(&out));
    assert!(
        !rig.guard
            .holds(&request("Read", json!({"file_path": "src/main.rs"})))
    );
}

#[test]
fn a_dot_dot_through_a_part_that_does_not_exist_is_held() {
    let rig = Rig::new();
    let path = format!(
        "{}/missing/../../other/token",
        text(&rig.at("data/runs/mine"))
    );
    assert!(
        rig.guard
            .holds(&request("Read", json!({"file_path": path})))
    );
}

#[test]
fn a_link_in_the_working_folder_to_a_row_is_held() {
    let rig = Rig::new();
    symlink(
        rig.at("data/runs/other"),
        rig.at("data/workspaces/mine/out"),
    )
    .unwrap();
    assert!(
        rig.guard
            .holds(&request("Read", json!({"file_path": "out/token"})))
    );
}

#[test]
fn a_path_that_starts_with_a_tilde_is_the_homes() {
    let rig = Rig::new();
    assert!(
        rig.guard
            .holds(&request("Read", json!({"file_path": "~/.ssh/id"})))
    );
    assert!(
        !rig.guard
            .holds(&request("Read", json!({"file_path": "~/notes.txt"})))
    );
}

#[test]
fn a_notebook_path_and_a_path_are_read_as_a_file_path_is() {
    let rig = Rig::new();
    let other = rig.at("data/runs/other");
    let notebook = request(
        "NotebookEdit",
        json!({"notebook_path": text(&other.join("a.ipynb"))}),
    );
    assert!(rig.guard.holds(&notebook));
    assert!(rig.guard.holds(&request(
        "Grep",
        json!({"pattern": "x", "path": text(&other)})
    )));
}

#[test]
fn a_grep_or_a_glob_with_no_path_looks_in_the_working_folder_and_is_not_held() {
    let rig = Rig::new();
    assert!(!rig.guard.holds(&request("Grep", json!({"pattern": "x"}))));
    assert!(
        !rig.guard
            .holds(&request("Glob", json!({"pattern": "**/*.rs"})))
    );
}

#[test]
fn a_glob_with_an_absolute_pattern_is_read_by_the_folder_it_starts_in() {
    let rig = Rig::new();
    let pattern = format!("{}/*", text(&rig.at("data/runs/other")));
    assert!(
        rig.guard
            .holds(&request("Glob", json!({"pattern": pattern})))
    );
    let own = format!("{}/*", text(&rig.at("data/runs/mine")));
    assert!(!rig.guard.holds(&request("Glob", json!({"pattern": own}))));
}

#[test]
fn a_grep_or_a_glob_over_a_folder_that_holds_a_row_is_held() {
    let rig = Rig::new();
    let root = rig.at("");
    assert!(rig.guard.holds(&request(
        "Grep",
        json!({"pattern": "t", "path": text(&root)})
    )));
    let pattern = format!("{}/**/token", text(&root));
    assert!(
        rig.guard
            .holds(&request("Glob", json!({"pattern": pattern})))
    );
    let home = rig.at("home");
    assert!(rig.guard.holds(&request(
        "Grep",
        json!({"pattern": "k", "path": text(&home)})
    )));
}

#[test]
fn a_grep_over_a_folder_that_holds_no_row_is_not_held() {
    let rig = Rig::new();
    let code = rig.at("home/code");
    fs::create_dir_all(&code).unwrap();
    assert!(!rig.guard.holds(&request(
        "Grep",
        json!({"pattern": "x", "path": text(&code)})
    )));
}

#[test]
fn a_read_of_a_folder_that_holds_a_row_is_not_held_by_what_the_folder_holds() {
    let rig = Rig::new();
    let home = rig.at("home");
    assert!(
        !rig.guard
            .holds(&request("Read", json!({"file_path": text(&home)})))
    );
}

#[test]
fn each_of_the_paths_an_adapter_sends_is_checked() {
    let rig = Rig::new();
    let mut asked = request("Read", json!({}));
    asked.paths = vec![
        text(&rig.at("data/runs/mine/token")).to_string(),
        text(&rig.at("data/runs/other/token")).to_string(),
    ];
    assert!(rig.guard.holds(&asked));
}

#[test]
fn a_tool_that_is_not_a_file_tool_is_never_held() {
    let rig = Rig::new();
    let other = rig.at("data/runs/other/token");
    assert!(
        !rig.guard
            .holds(&request("Bash", json!({"file_path": text(&other)})))
    );
}
