//! The dev-drive check (ts-0225-sz): the cargo feature `dev-drive` is never in a build a person runs.
//!
//! The feature puts a loopback listener in the app that clicks and types for the caller, so it belongs to the dev app
//! that `pnpm look start --app` starts and to nothing else. The check reads files and runs no cargo:
//!
//! - it is not in `default` in `app/src-tauri/Cargo.toml`, directly or through a feature that holds it;
//! - the only line that turns it on for a dependency is the app's own dev-dependency on itself (a test build);
//! - `tauri.conf.json`, every `package.json`, the workflows, every shell script and cargo's config do not name it
//!   (`pnpm look start --app` is a TypeScript script, and it is where the flag is passed);
//! - the module and the file's name are named only behind `cfg(feature = "dev-drive")`;
//! - the page driver is imported only by the two entries, behind the build flag, and never statically;
//! - the agent's UI tools, their manifest and their endpoint name no driver method.

use crate::walk;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

/// The feature's name, joined at run time so that this crate's own text is plain.
const FEATURE: &str = "dev-drive";
const APP_MANIFEST: &str = "app/src-tauri/Cargo.toml";
const APP_SRC: &str = "app/src-tauri/src/";
const GATE_WINDOW: usize = 4;

/// The methods of the drive, as the agent's tools must not name them.
const METHODS: [&str; 10] = [
    "snapshot",
    "click",
    "type",
    "key",
    "wait_for",
    "menu",
    "screenshot",
    "console",
    "reload",
    "quit",
];

/// The findings, each `path[:line]: what`. Empty when the feature is where it may be and nowhere else.
pub fn check(root: &Path) -> io::Result<Vec<String>> {
    let files = walk::files(
        root,
        &["toml", "json", "yml", "yaml", "sh", "rs", "ts", "tsx"],
        &[],
    )?;
    let mut problems = Vec::new();
    for entry in files {
        let rel = entry.rel.as_str();
        // This crate's text and tests name everything the check looks for.
        if rel.starts_with("checks/") {
            continue;
        }
        let name = rel.rsplit('/').next().unwrap_or(rel);
        let text = std::fs::read_to_string(&entry.path)?;
        if name == "Cargo.toml" {
            manifest(rel, &text, &mut problems);
        } else if names_the_feature_anywhere(rel, name) {
            if let Some(line) = text.lines().position(|line| line.contains(FEATURE)) {
                problems.push(format!(
                    "{rel}:{}: names {FEATURE}, which belongs to no config, script, workflow or release",
                    line + 1
                ));
            }
        } else if rel.ends_with(".rs") {
            rust_source(rel, &text, &mut problems);
        } else if rel.starts_with("app/src/") && (rel.ends_with(".ts") || rel.ends_with(".tsx")) {
            page_source(rel, &text, &mut problems);
        }
        agents_tools(rel, &text, &mut problems);
    }
    Ok(problems)
}

/// Files that may not name the feature at all: the Tauri config, every `package.json`, the workflows, shell scripts
/// and cargo's own config.
fn names_the_feature_anywhere(rel: &str, name: &str) -> bool {
    name == "package.json"
        || (name.starts_with("tauri.") && name.ends_with(".json"))
        || name.ends_with(".conf.json")
        || (rel.starts_with(".github/workflows/")
            && (name.ends_with(".yml") || name.ends_with(".yaml")))
        || name.ends_with(".sh")
        || (rel.starts_with(".cargo/") && name.starts_with("config"))
}

fn without_comment(line: &str) -> &str {
    line.split('#').next().unwrap_or(line)
}

/// A `Cargo.toml`: where the feature may be named, and whether `default` reaches it.
fn manifest(rel: &str, text: &str, problems: &mut Vec<String>) {
    let mut section = String::new();
    let mut features: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut open: Option<String> = None;
    for (index, raw) in text.lines().enumerate() {
        let line = without_comment(raw).trim();
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = header.trim().to_string();
            continue;
        }
        if section == "features" {
            collect_feature(line, &mut features, &mut open);
        }
        if !line.contains(FEATURE) || section == "features" {
            continue;
        }
        let at = format!("{rel}:{}", index + 1);
        let own = rel == APP_MANIFEST && line.contains("path = \".\"");
        if own && section == "dev-dependencies" {
            continue;
        }
        if own {
            problems.push(format!(
                "{at}: the app's own line with {FEATURE} is allowed in [dev-dependencies] only, not in [{section}]"
            ));
        } else {
            problems.push(format!(
                "{at}: turns {FEATURE} on for a dependency, which only the app's own [dev-dependencies] line may"
            ));
        }
    }
    if let Some(through) = reaches(&features, "default") {
        problems.push(format!(
            "{rel}: {FEATURE} is in the default features, through `{through}`"
        ));
    }
}

/// Reads one line of the `[features]` table: `name = [ "a", "b" ]`, over as many lines as the array takes.
fn collect_feature(
    line: &str,
    features: &mut BTreeMap<String, Vec<String>>,
    open: &mut Option<String>,
) {
    let (name, rest) = match open.clone() {
        Some(name) => (name, line),
        None => match line.split_once('=') {
            Some((name, rest)) => (name.trim().to_string(), rest),
            None => return,
        },
    };
    let entry = features.entry(name.clone()).or_default();
    // The text between each pair of quotes: the odd pieces of the split.
    entry.extend(rest.split('"').skip(1).step_by(2).map(str::to_string));
    *open = if rest.contains(']') { None } else { Some(name) };
}

/// The feature whose list names `FEATURE` and that `from` reaches (or `from` itself), if any.
fn reaches(features: &BTreeMap<String, Vec<String>>, from: &str) -> Option<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![from.to_string()];
    while let Some(name) = todo.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        for item in features.get(&name).into_iter().flatten() {
            if item == FEATURE {
                return Some(name);
            }
            todo.push(item.clone());
        }
    }
    None
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with("//")
}

/// A Rust file: the drive module is named only behind its cfg, and the drive file's name only in the module.
fn rust_source(rel: &str, text: &str, problems: &mut Vec<String>) {
    let in_module =
        rel.starts_with("app/src-tauri/src/drive") || rel.starts_with("app/src-tauri/tests/");
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if is_comment(line) {
            continue;
        }
        if line.contains("drive.json") && !in_module {
            problems.push(format!(
                "{rel}:{}: names drive.json outside the drive module (app/src-tauri/src/drive.rs)",
                index + 1
            ));
        }
        let uses = line.contains("drive::")
            || line.trim_start().starts_with("mod drive")
            || line.trim_start().starts_with("pub mod drive");
        if rel.starts_with(APP_SRC) && !in_module && uses {
            let from = index.saturating_sub(GATE_WINDOW);
            let gated = lines[from..=index]
                .iter()
                .any(|near| near.contains("cfg(feature = \"dev-drive\")"));
            if !gated {
                problems.push(format!(
                    "{rel}:{}: uses the drive module with no cfg(feature = \"{FEATURE}\") on the lines above",
                    index + 1
                ));
            }
        }
    }
}

/// A file of the page: the driver (`dev/drive`) is imported only by the two entries, dynamically, behind the flag.
fn page_source(rel: &str, text: &str, problems: &mut Vec<String>) {
    if rel.starts_with("app/src/dev/drive/") {
        return;
    }
    let entry = rel == "app/src/main.tsx" || rel == "app/src/bridge-main.tsx";
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if is_comment(line) || !line.contains("dev/drive") {
            continue;
        }
        let from = index.saturating_sub(2);
        let flagged = lines[from..index]
            .iter()
            .any(|near| near.contains("__COLLIDE_DEV_DRIVE__"));
        if !(entry && line.contains("import(") && flagged) {
            problems.push(format!(
                "{rel}:{}: imports dev/drive other than dynamically from an entry behind __COLLIDE_DEV_DRIVE__",
                index + 1
            ));
        }
    }
}

/// The agent's UI tools, their manifest and their endpoint name no method of the drive.
fn agents_tools(rel: &str, text: &str, problems: &mut Vec<String>) {
    let theirs = rel.starts_with("app/src/ui/")
        || rel == "app/src-tauri/ui-tools-manifest.json"
        || rel == "host/src/ui_tools.rs"
        || rel == "app/src-tauri/src/endpoint.rs";
    if !theirs {
        return;
    }
    for (index, line) in text.lines().enumerate() {
        if is_comment(line) {
            continue;
        }
        let named = METHODS
            .iter()
            .any(|method| line.contains(&format!("drive.{method}")))
            || line.contains("drive_reply");
        if named {
            problems.push(format!(
                "{rel}:{}: names a drive method, which the agent's UI tools and their endpoint must not have",
                index + 1
            ));
        }
    }
}
