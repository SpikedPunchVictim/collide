//! Positive controls for the dev-drive check (ts-0225-sz): a tree that turns the feature on in each forbidden place
//! fails with the place named, the places that may name it pass, and the repository passes.

mod support;

use collide_checks::dev_drive;
use support::Tree;

const MANIFEST: &str = r#"[package]
name = "collide-app"

[dependencies]
serde = "1"

[dev-dependencies]
collide-app-with-drive = { package = "collide-app", path = ".", features = ["dev-drive"] }

[features]
default = []
test-bridge = []
dev-drive = ["dep:objc2"]
"#;

const LIB: &str = "#[cfg(feature = \"dev-drive\")]\npub mod drive;\npub mod endpoint;\n";

const MAIN_TSX: &str = "if (__COLLIDE_DEV_DRIVE__) {\n  void import('./dev/drive/index.ts')\n}\n";

/// A tree the check passes: every place that may name the feature does, and no other does.
fn good() -> Tree {
    let tree = Tree::new();
    tree.write("app/src-tauri/Cargo.toml", MANIFEST);
    tree.write("app/src-tauri/src/lib.rs", LIB);
    tree.write(
        "app/src-tauri/src/drive.rs",
        "pub const FILE_NAME: &str = \"drive.json\";\n",
    );
    tree.write(
        "app/src-tauri/tauri.conf.json",
        "{\"build\": {\"frontendDist\": \"../dist\"}}\n",
    );
    tree.write(
        "package.json",
        "{\"scripts\": {\"drive\": \"node scripts/drive.ts\"}}\n",
    );
    tree.write("app/src/main.tsx", MAIN_TSX);
    tree.write("app/src/bridge-main.tsx", MAIN_TSX);
    tree.write("app/src/dev/drive/index.ts", "import './dom.ts'\n");
    tree.write(
        "app/src/ui/tools.ts",
        "export const tools = ['query', 'set_view']\n",
    );
    // The script that starts the dev app passes the feature, and is not read.
    tree.write(
        "scripts/look.ts",
        "const args = ['tauri', 'dev', '--features', 'dev-drive']\n",
    );
    tree
}

fn found(tree: &Tree) -> Vec<String> {
    dev_drive::check(tree.root()).unwrap()
}

/// The findings, each of which must name `path` and have `word` in it.
fn assert_one(tree: &Tree, path: &str, word: &str) {
    let found = found(tree);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(path), "{found:?}");
    assert!(found[0].contains(word), "{found:?}");
}

#[test]
fn the_places_that_may_name_the_feature_pass() {
    assert_eq!(found(&good()), Vec::<String>::new());
}

#[test]
fn the_feature_in_the_default_list_fails() {
    let tree = good();
    tree.write(
        "app/src-tauri/Cargo.toml",
        &MANIFEST.replace("default = []", "default = [\"dev-drive\"]"),
    );
    assert_one(&tree, "app/src-tauri/Cargo.toml", "default");
}

#[test]
fn a_default_feature_that_holds_the_feature_fails() {
    let tree = good();
    let manifest = MANIFEST
        .replace("default = []", "default = [\"tools\"]")
        .replace(
            "test-bridge = []",
            "test-bridge = []\ntools = [\"test-bridge\", \"dev-drive\"]",
        );
    tree.write("app/src-tauri/Cargo.toml", &manifest);
    assert_one(&tree, "app/src-tauri/Cargo.toml", "default");
}

#[test]
fn a_default_chain_of_two_features_fails() {
    let tree = good();
    let manifest = MANIFEST
        .replace("default = []", "default = [\"first\"]")
        .replace(
            "test-bridge = []",
            "first = [\"second\"]\nsecond = [\"dev-drive\"]",
        );
    tree.write("app/src-tauri/Cargo.toml", &manifest);
    assert_one(&tree, "app/src-tauri/Cargo.toml", "default");
}

#[test]
fn a_default_that_holds_other_features_passes() {
    let tree = good();
    let manifest = MANIFEST.replace("default = []", "default = [\"test-bridge\"]");
    tree.write("app/src-tauri/Cargo.toml", &manifest);
    assert_eq!(found(&tree), Vec::<String>::new());
}

#[test]
fn another_crate_that_depends_on_the_app_with_the_feature_fails() {
    let tree = good();
    tree.write(
        "host/Cargo.toml",
        "[dependencies]\ncollide-app = { path = \"../app/src-tauri\", features = [\"dev-drive\"] }\n",
    );
    assert_one(&tree, "host/Cargo.toml", "dev-drive");
}

#[test]
fn the_feature_given_by_a_dependency_line_of_the_workspace_root_fails() {
    let tree = good();
    tree.write(
        "Cargo.toml",
        "[workspace.dependencies]\ncollide-app = { path = \"app/src-tauri\", features = [\"dev-drive\"] }\n",
    );
    assert_one(&tree, "Cargo.toml", "dev-drive");
}

#[test]
fn the_apps_own_line_in_its_normal_dependencies_fails() {
    let tree = good();
    let manifest = MANIFEST.replace(
        "serde = \"1\"",
        "serde = \"1\"\ncollide-app-with-drive = { package = \"collide-app\", path = \".\", \
         features = [\"dev-drive\"] }",
    );
    tree.write("app/src-tauri/Cargo.toml", &manifest);
    assert_one(&tree, "app/src-tauri/Cargo.toml", "dev-dependencies");
}

#[test]
fn a_dev_dependency_of_the_app_on_another_path_with_the_feature_fails() {
    let tree = good();
    let manifest = MANIFEST.replace("path = \".\"", "path = \"../other\"");
    tree.write("app/src-tauri/Cargo.toml", &manifest);
    assert_one(&tree, "app/src-tauri/Cargo.toml", "dev-drive");
}

#[test]
fn the_tauri_config_naming_the_feature_fails_in_build_and_in_bundle() {
    for section in ["build", "bundle"] {
        let tree = good();
        tree.write(
            "app/src-tauri/tauri.conf.json",
            &format!("{{\"{section}\": {{\"features\": [\"dev-drive\"]}}}}\n"),
        );
        assert_one(&tree, "app/src-tauri/tauri.conf.json", "dev-drive");
    }
}

#[test]
fn a_package_script_workflow_shell_script_or_cargo_config_naming_it_fails() {
    let places = [
        (
            "app/package.json",
            "{\"scripts\": {\"release\": \"tauri build --features dev-drive\"}}\n",
        ),
        (
            ".github/workflows/release.yml",
            "run: pnpm tauri build --features dev-drive\n",
        ),
        (
            ".github/workflows/ci.yaml",
            "run: cargo build --features dev-drive\n",
        ),
        (
            "scripts/release.sh",
            "cargo build --release --features dev-drive\n",
        ),
        (
            ".cargo/config.toml",
            "[alias]\nrel = \"build --features dev-drive\"\n",
        ),
    ];
    for (path, text) in places {
        let tree = good();
        tree.write(path, text);
        assert_one(&tree, path, "dev-drive");
    }
}

#[test]
fn the_module_without_its_cfg_fails() {
    let tree = good();
    tree.write(
        "app/src-tauri/src/lib.rs",
        "pub mod drive;\npub mod endpoint;\n",
    );
    assert_one(&tree, "app/src-tauri/src/lib.rs", "drive");
}

#[test]
fn a_use_of_the_module_without_a_cfg_near_it_fails() {
    let tree = good();
    let lib = format!("{LIB}\nfn start() {{\n    drive::start();\n}}\n");
    tree.write("app/src-tauri/src/lib.rs", &lib);
    assert_one(&tree, "app/src-tauri/src/lib.rs", "drive");
}

#[test]
fn a_use_of_the_module_a_line_or_two_below_its_cfg_passes() {
    let tree = good();
    let lib = format!(
        "{LIB}\nfn start() {{\n    #[cfg(feature = \"dev-drive\")]\n    {{\n        drive::start();\n    }}\n}}\n"
    );
    tree.write("app/src-tauri/src/lib.rs", &lib);
    assert_eq!(found(&tree), Vec::<String>::new());
}

#[test]
fn the_files_name_outside_the_module_fails() {
    for path in [
        "host/src/x.rs",
        "app/src-tauri/src/endpoint.rs",
        "core/src/y.rs",
    ] {
        let tree = good();
        tree.write(path, "const F: &str = \"drive.json\";\n");
        assert_one(&tree, path, "drive.json");
    }
}

#[test]
fn the_page_driver_imported_statically_or_outside_the_flag_fails() {
    let tree = good();
    tree.write(
        "app/src/main.tsx",
        "import { start } from './dev/drive/index.ts'\n",
    );
    assert_one(&tree, "app/src/main.tsx", "dev/drive");

    let tree = good();
    tree.write(
        "app/src/bridge-main.tsx",
        "void import('./dev/drive/index.ts')\n",
    );
    assert_one(&tree, "app/src/bridge-main.tsx", "dev/drive");
}

#[test]
fn the_page_driver_imported_by_any_other_file_fails() {
    let tree = good();
    tree.write("app/src/App.tsx", &format!("{MAIN_TSX}\n"));
    assert_one(&tree, "app/src/App.tsx", "dev/drive");
}

#[test]
fn a_driver_method_in_the_agents_tools_manifest_or_endpoint_fails() {
    for (path, text) in [
        ("app/src/ui/tools.ts", "export const t = 'drive.click'\n"),
        ("app/src/ui/validate.ts", "const x = 'drive.snapshot'\n"),
        (
            "app/src-tauri/ui-tools-manifest.json",
            "{\"tools\": [{\"name\": \"drive.type\"}]}\n",
        ),
        ("host/src/ui_tools.rs", "const M: &str = \"drive.key\";\n"),
        (
            "app/src-tauri/src/endpoint.rs",
            "const M: &str = \"drive_reply\";\n",
        ),
    ] {
        let tree = good();
        tree.write(path, text);
        assert_one(&tree, path, "drive");
    }
}
