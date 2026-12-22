//! Filesystem top-level marker scanner feeding [`collide_core::stack_presets`] (ts-0329-fw).

use collide_core::stack_presets::{
    MergedStackConfig, StackPreset, detect_stack_presets, merge_presets,
};
use std::fs;
use std::io;
use std::path::Path;

/// Reads top-level filenames in `repo_root` (non-recursively) and returns matching built-in stack presets.
pub fn detect_repo_presets(repo_root: &Path) -> io::Result<Vec<StackPreset>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(repo_root)? {
        let entry = entry?;
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(detect_stack_presets(&names))
}

/// Detects and merges all matching stack presets for `repo_root`.
pub fn merged_repo_presets(repo_root: &Path) -> io::Result<MergedStackConfig> {
    let presets = detect_repo_presets(repo_root)?;
    Ok(merge_presets(&presets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use collide_core::stack_presets::StackKind;

    #[test]
    fn detects_collides_own_polyglot_rust_and_pnpm_repository() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let merged = merged_repo_presets(repo_root).unwrap();
        let kinds: Vec<StackKind> = merged.presets.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [StackKind::RustCargo, StackKind::NodePnpm]);
        assert!(merged.seed_artifact_paths.contains(&"target".to_string()));
        assert!(
            merged
                .seed_artifact_paths
                .contains(&"node_modules".to_string())
        );
    }
}
