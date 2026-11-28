//! The files of the person's snapshots in the host (ts-0204-ea; 0.11, A view and a lens are two things): where a
//! snapshot is written, what it holds, what a name may be and what a lens may say. No daemon runs and no process
//! starts. Every path is below the test's own temp root, which stands in for the home.

mod common;

use collide_core::owner::{LensRest, SnapshotGroup, SnapshotLens, SnapshotSource};
use collide_host::snapshots::{
    SnapshotError, check_snapshot_name, delete_snapshot, list_snapshots, read_snapshot,
    save_snapshot, snapshots_dir,
};
use common::TempRoot;
use std::fs;
use std::os::unix::fs::PermissionsExt;

fn lens() -> SnapshotLens {
    SnapshotLens {
        title: "Related code".to_string(),
        groups: vec![
            SnapshotGroup {
                name: "Quantities".to_string(),
                ids: vec!["plan:ts-0001".to_string(), "plan:ts-0002".to_string()],
                reason: "both parse amounts".to_string(),
            },
            SnapshotGroup {
                name: "Dates".to_string(),
                ids: vec!["plan:ts-0003".to_string()],
                reason: "they format a date".to_string(),
            },
        ],
        rest: LensRest::Dim,
        source: SnapshotSource::Agent {
            agent: "claude-haiku".to_string(),
            model: "haiku".to_string(),
        },
        at: "2026-11-28T10:00:00Z".to_string(),
    }
}

fn invalid(result: Result<impl std::fmt::Debug, SnapshotError>) -> String {
    match result {
        Err(SnapshotError::Invalid(why)) => why,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_snapshot_is_one_file_in_the_snapshots_folder_of_the_board_and_readable_by_the_person_alone() {
    let root = TempRoot::new();

    let path = save_snapshot(
        root.path(),
        "board-1",
        "Related code",
        &lens(),
        1_000,
        false,
    )
    .unwrap();

    let expected = root
        .path()
        .join(".config/collide/boards/board-1/snapshots/Related code.json");
    assert_eq!(path, expected);
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let held: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(held["saved_at_ms"], 1_000);
    assert_eq!(held["lens"]["groups"][0]["reason"], "both parse amounts");
    assert_eq!(held["lens"]["groups"][1]["ids"][0], "plan:ts-0003");
    assert_eq!(held["lens"]["at"], "2026-11-28T10:00:00Z");
    let views = root.path().join(".config/collide/boards/board-1/views");
    assert!(
        !views.exists(),
        "a snapshot is never a view, and no view file is made"
    );
}

#[test]
fn a_saved_snapshot_is_listed_and_opened_with_the_same_groups_and_deleted() {
    let root = TempRoot::new();
    save_snapshot(root.path(), "board-1", "old", &lens(), 1_000, false).unwrap();
    save_snapshot(root.path(), "board-1", "new", &lens(), 2_000, false).unwrap();

    let (listed, problems) = list_snapshots(root.path(), "board-1").unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    let names: Vec<(&str, u64, u32, u32)> = listed
        .iter()
        .map(|entry| {
            (
                entry.name.as_str(),
                entry.saved_at_ms,
                entry.groups,
                entry.tasks,
            )
        })
        .collect();
    assert_eq!(
        names,
        [("new", 2_000, 2, 3), ("old", 1_000, 2, 3)],
        "newest first"
    );
    let (name, at, opened) = read_snapshot(root.path(), "board-1", "old").unwrap();
    assert_eq!((name.as_str(), at), ("old", 1_000));
    assert_eq!(opened, lens());

    delete_snapshot(root.path(), "board-1", "old").unwrap();

    let (left, _) = list_snapshots(root.path(), "board-1").unwrap();
    assert_eq!(left.len(), 1);
    assert!(matches!(
        read_snapshot(root.path(), "board-1", "old"),
        Err(SnapshotError::NotFound(_))
    ));
    assert!(matches!(
        delete_snapshot(root.path(), "board-1", "old"),
        Err(SnapshotError::NotFound(_))
    ));
}

#[test]
fn a_board_with_no_snapshots_lists_none_and_makes_no_folder() {
    let root = TempRoot::new();

    let (listed, problems) = list_snapshots(root.path(), "board-1").unwrap();

    assert!(listed.is_empty() && problems.is_empty());
    assert!(!root.path().join(".config/collide").exists());
}

#[test]
fn a_second_save_under_a_name_is_refused_unless_it_may_overwrite() {
    let root = TempRoot::new();
    save_snapshot(root.path(), "board-1", "mine", &lens(), 1_000, false).unwrap();

    let again = save_snapshot(root.path(), "board-1", "mine", &lens(), 2_000, false);
    assert!(matches!(again, Err(SnapshotError::Exists(_))), "{again:?}");
    assert_eq!(
        read_snapshot(root.path(), "board-1", "mine").unwrap().1,
        1_000
    );

    save_snapshot(root.path(), "board-1", "mine", &lens(), 3_000, true).unwrap();
    assert_eq!(
        read_snapshot(root.path(), "board-1", "mine").unwrap().1,
        3_000
    );
}

#[test]
fn a_name_that_is_not_a_file_name_is_refused_with_plain_text_and_nothing_is_written() {
    let root = TempRoot::new();
    let bad = [
        "a/b",
        "../up",
        "a\\b",
        "..",
        ".",
        ".hidden",
        "tab\there",
        "line\nbreak",
        "nul\0byte",
        "",
        "   ",
    ];
    for name in bad {
        let why = invalid(save_snapshot(
            root.path(),
            "board-1",
            name,
            &lens(),
            1,
            false,
        ));
        assert!(!why.is_empty() && why.is_ascii(), "{name:?}: {why}");
        assert!(!why.contains("os error"), "{name:?}: {why}");
        invalid(read_snapshot(root.path(), "board-1", name));
        invalid(delete_snapshot(root.path(), "board-1", name));
    }
    let long = "x".repeat(65);
    invalid(save_snapshot(
        root.path(),
        "board-1",
        &long,
        &lens(),
        1,
        false,
    ));
    assert!(
        !root.path().join(".config").exists(),
        "no folder was made for a refused name"
    );
    assert!(!root.path().join("up.json").exists());
}

#[test]
fn a_name_is_kept_as_typed_but_for_the_spaces_at_its_ends() {
    assert_eq!(
        check_snapshot_name("  Related code  ").unwrap(),
        "Related code"
    );
    assert_eq!(check_snapshot_name("v1.2 (draft)").unwrap(), "v1.2 (draft)");
    assert_eq!(
        check_snapshot_name(&"é".repeat(64))
            .unwrap()
            .chars()
            .count(),
        64
    );
}

#[test]
fn text_over_the_caps_of_0_9_is_refused_with_plain_text_and_nothing_is_written() {
    let root = TempRoot::new();
    let mut cases: Vec<(&str, SnapshotLens)> = Vec::new();
    let mut with = |what: &'static str, change: &dyn Fn(&mut SnapshotLens)| {
        let mut made = lens();
        change(&mut made);
        cases.push((what, made));
    };
    with("title", &|l| l.title = "t".repeat(81));
    with("empty title", &|l| l.title = " ".to_string());
    with("group name", &|l| l.groups[0].name = "n".repeat(61));
    with("reason", &|l| l.groups[0].reason = "r".repeat(601));
    with("empty reason", &|l| l.groups[0].reason = String::new());
    with("no groups", &|l| l.groups.clear());
    with("thirteen groups", &|l| {
        l.groups = (0..13)
            .map(|n| SnapshotGroup {
                name: format!("g{n}"),
                ids: vec![format!("plan:t{n}")],
                reason: "why".to_string(),
            })
            .collect();
    });
    with("a group with no id", &|l| l.groups[0].ids.clear());
    with("an id in two groups", &|l| {
        l.groups[1].ids = vec!["plan:ts-0001".to_string()]
    });
    with("over 500 ids", &|l| {
        l.groups[0].ids = (0..501).map(|n| format!("plan:t{n}")).collect();
    });
    with("control character in a reason", &|l| {
        l.groups[0].reason = "a\u{7}b".to_string()
    });
    with("a line break in the title", &|l| {
        l.title = "a\nb".to_string()
    });
    for (what, made) in &cases {
        let why = invalid(save_snapshot(root.path(), "board-1", "x", made, 1, false));
        assert!(!why.is_empty(), "{what}");
    }
    assert!(
        !root.path().join(".config").exists(),
        "nothing was written for a refused lens"
    );
    let at_the_caps = SnapshotLens {
        title: "t".repeat(80),
        groups: vec![SnapshotGroup {
            name: "n".repeat(60),
            ids: (0..500).map(|n| format!("plan:t{n}")).collect(),
            reason: "r".repeat(600),
        }],
        ..lens()
    };
    save_snapshot(root.path(), "board-1", "caps", &at_the_caps, 1, false).unwrap();
}

#[test]
fn a_board_id_that_is_not_a_safe_name_is_refused() {
    let root = TempRoot::new();
    for id in ["../escape", "a/b", "..", "", ".hidden", "x y"] {
        assert!(snapshots_dir(root.path(), id).is_err(), "{id:?}");
        invalid(save_snapshot(root.path(), id, "x", &lens(), 1, false));
        assert!(list_snapshots(root.path(), id).is_err(), "{id:?}");
    }
    assert!(!root.path().join(".config").exists());
}

#[test]
fn a_file_that_is_not_a_snapshot_is_named_in_the_problems_and_never_drawn() {
    let root = TempRoot::new();
    save_snapshot(root.path(), "board-1", "fine", &lens(), 1_000, false).unwrap();
    let folder = snapshots_dir(root.path(), "board-1").unwrap();
    fs::write(folder.join("junk.json"), "not json at all").unwrap();
    fs::write(folder.join("notes.txt"), "not listed").unwrap();
    let over = serde_json::json!({
        "version": 1, "saved_at_ms": 5,
        "lens": { "title": "t".repeat(500), "rest": "dim", "at": "x", "source": { "kind": "external" },
                  "groups": [{ "name": "g", "ids": ["plan:a"], "reason": "r" }] }
    });
    fs::write(folder.join("over.json"), over.to_string()).unwrap();
    let outside = root.path().join("elsewhere.json");
    fs::write(&outside, "{}").unwrap();
    std::os::unix::fs::symlink(&outside, folder.join("link.json")).unwrap();

    let (listed, problems) = list_snapshots(root.path(), "board-1").unwrap();

    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "fine");
    let all = problems.join("\n");
    for file in ["junk.json", "over.json", "link.json"] {
        assert!(all.contains(file), "{file} is named in: {all}");
    }
    assert!(!all.contains("notes.txt"));
    assert!(matches!(
        read_snapshot(root.path(), "board-1", "over"),
        Err(SnapshotError::Failed(_))
    ));
    assert!(matches!(
        delete_snapshot(root.path(), "board-1", "link"),
        Err(SnapshotError::Blocked(_))
    ));
    assert!(outside.exists(), "the link's target was not touched");
}

#[test]
fn a_snapshot_is_not_written_through_a_link_to_the_folder_or_the_file() {
    let root = TempRoot::new();
    let board = snapshots_dir(root.path(), "board-1")
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    fs::create_dir_all(&board).unwrap();
    let elsewhere = root.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, board.join("snapshots")).unwrap();

    let result = save_snapshot(root.path(), "board-1", "x", &lens(), 1, false);

    assert!(
        matches!(result, Err(SnapshotError::Blocked(_))),
        "{result:?}"
    );
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn a_lens_without_a_model_or_from_an_external_client_is_kept() {
    let root = TempRoot::new();
    let external = SnapshotLens {
        source: SnapshotSource::External {},
        ..lens()
    };
    save_snapshot(root.path(), "board-1", "ext", &external, 1, false).unwrap();

    let (_, _, opened) = read_snapshot(root.path(), "board-1", "ext").unwrap();

    assert_eq!(opened.source, SnapshotSource::External {});
}
