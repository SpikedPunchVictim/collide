//! Built-in zero-config stack presets and top-level marker detector (ts-0329-fw).
//!
//! Pure declarative data and marker matching with zero filesystem I/O so `core` tests cover single-stack and
//! polyglot repos directly, and `host` simply feeds top-level directory names from a repository root.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Supported built-in stack presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StackKind {
    RustCargo,
    NodePnpm,
    NodeNpm,
    PythonPytest,
    Go,
}

/// Declarative zero-config preset for one technology stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackPreset {
    pub kind: StackKind,
    pub id: String,
    pub name: String,
    pub fast_check: String,
    pub full_check: String,
    pub allowed_hosts: Vec<String>,
    /// Ignored build-artifact directories suitable for one-way CoW template seeding (`ts-0321-cf`).
    pub seed_artifact_paths: Vec<String>,
}

/// Combined defaults when a repository uses multiple stacks (e.g., Rust + pnpm).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MergedStackConfig {
    pub presets: Vec<StackPreset>,
    pub fast_checks: Vec<String>,
    pub full_checks: Vec<String>,
    pub allowed_hosts: Vec<String>,
    pub seed_artifact_paths: Vec<String>,
}

pub fn rust_cargo_preset() -> StackPreset {
    StackPreset {
        kind: StackKind::RustCargo,
        id: "rust-cargo".to_string(),
        name: "Rust (Cargo)".to_string(),
        fast_check: "cargo check --workspace".to_string(),
        full_check: "cargo test --workspace".to_string(),
        allowed_hosts: vec![
            "crates.io".to_string(),
            "index.crates.io".to_string(),
            "static.crates.io".to_string(),
        ],
        seed_artifact_paths: vec!["target".to_string()],
    }
}

pub fn node_pnpm_preset() -> StackPreset {
    StackPreset {
        kind: StackKind::NodePnpm,
        id: "node-pnpm".to_string(),
        name: "Node / TypeScript (pnpm)".to_string(),
        fast_check: "pnpm typecheck".to_string(),
        full_check: "pnpm test".to_string(),
        allowed_hosts: vec!["registry.npmjs.org".to_string()],
        seed_artifact_paths: vec!["node_modules".to_string()],
    }
}

pub fn node_npm_preset() -> StackPreset {
    StackPreset {
        kind: StackKind::NodeNpm,
        id: "node-npm".to_string(),
        name: "Node / TypeScript (npm)".to_string(),
        fast_check: "npm run typecheck".to_string(),
        full_check: "npm test".to_string(),
        allowed_hosts: vec!["registry.npmjs.org".to_string()],
        seed_artifact_paths: vec!["node_modules".to_string()],
    }
}

pub fn python_pytest_preset() -> StackPreset {
    StackPreset {
        kind: StackKind::PythonPytest,
        id: "python-pytest".to_string(),
        name: "Python (pytest)".to_string(),
        fast_check: "pytest -q -x".to_string(),
        full_check: "pytest".to_string(),
        allowed_hosts: vec![
            "pypi.org".to_string(),
            "files.pythonhosted.org".to_string(),
        ],
        seed_artifact_paths: vec![".venv".to_string()],
    }
}

pub fn go_preset() -> StackPreset {
    StackPreset {
        kind: StackKind::Go,
        id: "go".to_string(),
        name: "Go".to_string(),
        fast_check: "go vet ./...".to_string(),
        full_check: "go test ./...".to_string(),
        allowed_hosts: vec![
            "proxy.golang.org".to_string(),
            "sum.golang.org".to_string(),
        ],
        seed_artifact_paths: Vec::new(),
    }
}

/// Detects matching built-in stack presets from top-level entry names in a repository root.
pub fn detect_stack_presets(top_level_entries: &[String]) -> Vec<StackPreset> {
    let entries: BTreeSet<&str> = top_level_entries.iter().map(String::as_str).collect();
    let mut found = Vec::new();
    if entries.contains("Cargo.toml") {
        found.push(rust_cargo_preset());
    }
    if entries.contains("package.json") {
        if entries.contains("pnpm-lock.yaml") || entries.contains("pnpm-workspace.yaml") {
            found.push(node_pnpm_preset());
        } else {
            found.push(node_npm_preset());
        }
    }
    if entries.contains("pyproject.toml") || entries.contains("pytest.ini") {
        found.push(python_pytest_preset());
    }
    if entries.contains("go.mod") {
        found.push(go_preset());
    }
    found
}

/// Merges one or more detected stack presets into deduplicated check commands, host allowlists, and CoW seed paths.
pub fn merge_presets(presets: &[StackPreset]) -> MergedStackConfig {
    let mut hosts = BTreeSet::new();
    let mut seeds = BTreeSet::new();
    let mut fast_checks = Vec::new();
    let mut full_checks = Vec::new();

    for preset in presets {
        fast_checks.push(preset.fast_check.clone());
        full_checks.push(preset.full_check.clone());
        for host in &preset.allowed_hosts {
            hosts.insert(host.clone());
        }
        for seed in &preset.seed_artifact_paths {
            seeds.insert(seed.clone());
        }
    }

    MergedStackConfig {
        presets: presets.to_vec(),
        fast_checks,
        full_checks,
        allowed_hosts: hosts.into_iter().collect(),
        seed_artifact_paths: seeds.into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn detects_single_stack_repos_accurately() {
        let rust = detect_stack_presets(&list(&["Cargo.toml", "src"]));
        assert_eq!(rust.len(), 1);
        assert_eq!(rust[0].kind, StackKind::RustCargo);
        assert_eq!(rust[0].seed_artifact_paths, ["target"]);

        let py = detect_stack_presets(&list(&["pyproject.toml", "tests"]));
        assert_eq!(py.len(), 1);
        assert_eq!(py[0].kind, StackKind::PythonPytest);

        let go = detect_stack_presets(&list(&["go.mod", "main.go"]));
        assert_eq!(go.len(), 1);
        assert_eq!(go[0].kind, StackKind::Go);
    }

    #[test]
    fn detects_and_merges_polyglot_rust_plus_pnpm_repos() {
        let presets = detect_stack_presets(&list(&[
            "Cargo.toml",
            "package.json",
            "pnpm-lock.yaml",
            "README.md",
        ]));
        assert_eq!(
            presets.iter().map(|p| p.kind).collect::<Vec<_>>(),
            [StackKind::RustCargo, StackKind::NodePnpm]
        );
        let merged = merge_presets(&presets);
        assert_eq!(
            merged.fast_checks,
            ["cargo check --workspace", "pnpm typecheck"]
        );
        assert_eq!(
            merged.seed_artifact_paths,
            ["node_modules", "target"]
        );
        assert!(merged.allowed_hosts.contains(&"crates.io".to_string()));
        assert!(
            merged
                .allowed_hosts
                .contains(&"registry.npmjs.org".to_string())
        );
    }
}
