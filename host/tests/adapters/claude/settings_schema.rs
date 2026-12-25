//! The generated `settings.json` against Claude's published schema, offline (ts-0068-wx; 0.3, Settings that fail
//! validation are ignored silently under `-p`). The schema is vendored (`fixtures/claude-code-settings.schema.json`; its
//! source note says where it came from) and Rust has no JSON Schema validator here, so the check is in two steps:
//!
//! 1. this test renders the adapter's settings in each guard mode and compares them with the two golden files
//!    (`fixtures/generated-settings.<mode>.golden.json`). When one differs it writes the new golden over the old and
//!    fails, so a change to the settings is a visible change to a committed file;
//! 2. `packages/claude-contract` validates both golden files against the schema with `ajv` (`pnpm test`), and checks
//!    that a settings file the schema rejects is rejected, so the validator is known to be able to fail.
//!
//! The test never touches the network.

use super::sandbox_settings::Tree;
use super::{plain_role, request};
use collide_core::guard_mode::GuardMode;
use collide_host::adapters::claude::snapshot::snapshot_files;
use serde_json::Map;
use std::fs;
use std::path::PathBuf;

const DEFINITION: &str = "---\nname: builder\ndescription: Builds the thing\n---\nYou build.\n";

/// One golden file per guard mode (ts-0249-zx): the two modes write different permissions.
/// Linux has its own, for its sandbox is told more ([`collide_host::adapters::claude::sandbox_settings::DENIED_ENV`]).
#[cfg(target_os = "linux")]
const GOLDENS: [(GuardMode, &str); 2] = [
    (
        GuardMode::Contained,
        "generated-settings.contained.linux.golden.json",
    ),
    (
        GuardMode::AskEverything,
        "generated-settings.ask-everything.linux.golden.json",
    ),
];
#[cfg(not(target_os = "linux"))]
const GOLDENS: [(GuardMode, &str); 2] = [
    (
        GuardMode::Contained,
        "generated-settings.contained.golden.json",
    ),
    (
        GuardMode::AskEverything,
        "generated-settings.ask-everything.golden.json",
    ),
];

/// The settings the adapter writes for a plan over a temp tree, with the tree's real path written as `/golden` and the
/// user id as 501, so the file is the same on every machine (`/tmp` is `/private/tmp` here, a link on macOS).
fn golden_settings(mode: GuardMode) -> collide_host::adapters::claude::snapshot::SnapshotFiles {
    let tree = Tree::new();
    let mut plan = tree.plan(mode, &["/tmp/cdt-**"], &["crates.io"]);
    plan.uid = 501;
    // A blanked `env` name (ts-0256-jw), so the schema check covers the `env` key too.
    plan.blank_env = vec!["MY_API_KEY".into()];
    let mut request = request(plain_role());
    request.sandbox = plan;
    let mut files = snapshot_files(&request, DEFINITION, &Map::new()).expect("files");
    let real = collide_host::os::fs::canonicalize(tree.root.path()).unwrap();
    // The run's own transcript folder is named from its path with every other character made a `-`.
    let encoded: String = real
        .to_str()
        .unwrap()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    files.settings = files
        .settings
        .replace(real.to_str().unwrap(), "/golden")
        .replace(&encoded, "-golden")
        .replace("/private/tmp/cdt-**", "/tmp/cdt-**");
    files
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/adapters/claude/fixtures")
        .join(name)
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the golden files hold the paths and the read-deny rows of Unix"
)]
fn settings_golden_is_what_the_adapter_generates_in_both_modes() {
    let mut changed = Vec::new();
    for (mode, name) in GOLDENS {
        let files = golden_settings(mode);
        let path = golden_path(name);
        let golden = fs::read_to_string(&path).unwrap_or_default();
        if golden != files.settings {
            fs::write(&path, &files.settings).expect("the golden file is written");
            changed.push(path.display().to_string());
        }
    }
    assert!(
        changed.is_empty(),
        "the generated settings.json changed; {changed:?} was rewritten. Run `pnpm --filter @collide/claude-contract \
         test` to validate it against Claude's schema, then keep the change."
    );
}

#[test]
fn the_two_golden_files_differ_where_the_modes_differ() {
    let read = |name: &str| fs::read_to_string(golden_path(name)).expect("a golden file");
    let contained: serde_json::Value = serde_json::from_str(&read(GOLDENS[0].1)).unwrap();
    let asking: serde_json::Value = serde_json::from_str(&read(GOLDENS[1].1)).unwrap();
    assert_eq!(contained["sandbox"]["autoAllowBashIfSandboxed"], true);
    assert_eq!(asking["sandbox"]["autoAllowBashIfSandboxed"], false);
    assert!(contained["permissions"]["allow"].is_array());
    assert!(asking["permissions"].get("allow").is_none());
    assert_eq!(
        contained["hooks"]["PreToolUse"],
        asking["hooks"]["PreToolUse"]
    );
}

#[test]
fn the_vendored_schema_is_the_file_the_source_note_describes() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/adapters/claude/fixtures");
    let schema = fs::read(dir.join("claude-code-settings.schema.json")).expect("the schema");
    let note = fs::read_to_string(dir.join("claude-code-settings.schema.source.md")).expect("note");
    assert!(
        note.contains(&format!("{} bytes", group_thousands(schema.len()))),
        "the note's size is the file's"
    );
    let value: serde_json::Value = serde_json::from_slice(&schema).expect("the schema is JSON");
    assert!(value["properties"]["hooks"].is_object());
    assert!(value["properties"]["autoMemoryEnabled"].is_object());
}

fn group_thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
