//! The tool manifest the shell embeds (0.2, 0.11; ts-0202-ab): the file `scripts/gen-ui-tools.ts` writes from the
//! window's TypeScript. The shell answers `tools/list` from it with the window closed, so these tests read it as the
//! shell does: through `ToolManifest`, and through a `tools/list` of the endpoint. No listener, no process, no window.

use collide_app::ui_tools_manifest;
use collide_host::clock::SystemClocks;
use collide_host::secret_store::{MemorySecretStore, SecretStore};
use collide_host::ui_tools::{
    ENDPOINT_TOKEN_ITEM, Handled, HttpRequest, SecretStoreTokens, UiToolsEndpoint, Window,
};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

const PORT: u16 = 47_822;
const TOKEN: &str = "manifest-test-token";
const FIVE: [&str; 5] = ["query", "set_view", "show_groups", "highlight", "open"];

fn file_text() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui-tools-manifest.json");
    std::fs::read_to_string(path).expect("the committed manifest")
}

#[test]
fn the_embedded_manifest_is_a_valid_manifest_of_the_five_tools() {
    let manifest = ui_tools_manifest();
    manifest.check().expect("the manifest passes its checks");
    let names: Vec<&str> = manifest.0.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, FIVE);
}

#[test]
fn the_embedded_manifest_is_the_committed_file_with_nothing_dropped_on_the_way() {
    let embedded = serde_json::to_value(ui_tools_manifest()).unwrap();
    let file: Value = serde_json::from_str(&file_text()).unwrap();
    assert_eq!(embedded, file);
}

#[test]
fn only_query_is_read_only_so_the_cap_counts_every_other_call() {
    let manifest = ui_tools_manifest();
    for name in FIVE {
        assert_eq!(manifest.is_read_only(name), name == "query", "{name}");
    }
}

#[test]
fn no_tool_launches_accepts_edits_or_deletes() {
    let manifest = ui_tools_manifest();
    assert_eq!(manifest.0.len(), FIVE.len());
    for tool in &manifest.0 {
        for word in ["launch", "accept", "edit", "delete", "remove"] {
            assert!(!tool.name.contains(word), "{} names {word}", tool.name);
        }
        let properties = tool.input_schema["properties"]
            .as_object()
            .expect("an object schema lists its properties");
        for key in properties.keys() {
            for word in ["path", "file", "command"] {
                assert!(!key.contains(word), "{}.{key} takes a {word}", tool.name);
            }
        }
    }
}

#[test]
fn every_line_of_the_file_fits_in_120_columns() {
    let long: Vec<String> = file_text()
        .lines()
        .filter(|line| line.chars().count() > 120)
        .map(str::to_string)
        .collect();
    assert_eq!(long, Vec::<String>::new());
}

struct NoWindow;

impl Window for NoWindow {
    fn is_open(&self) -> bool {
        false
    }
    fn send(&mut self, _: collide_core::ui_tools::UiToolsRequest) {}
}

#[test]
fn tools_list_of_the_endpoint_names_the_five_tools_with_the_window_closed() {
    let secrets = MemorySecretStore::default();
    secrets
        .set(
            ENDPOINT_TOKEN_ITEM,
            &collide_host::secret_store::Secret::new(TOKEN),
        )
        .unwrap();
    let secrets: Arc<dyn SecretStore> = Arc::new(secrets);
    let mut endpoint = UiToolsEndpoint::new(
        PORT,
        ui_tools_manifest(),
        Box::new(SecretStoreTokens::new(secrets, Arc::new(|_| {}))),
        Box::new(NoWindow),
        Box::new(SystemClocks),
    )
    .expect("the embedded manifest is valid");
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let request = HttpRequest {
        method: "POST".into(),
        path: "/mcp".into(),
        headers: vec![
            ("Host".into(), format!("127.0.0.1:{PORT}")),
            ("Content-Type".into(), "application/json".into()),
            ("Authorization".into(), format!("Bearer {TOKEN}")),
        ],
        body: serde_json::to_vec(&body).unwrap(),
    };
    let Handled::Response(answer) = endpoint.handle(&request) else {
        panic!("tools/list is answered by the shell alone");
    };
    assert_eq!(answer.status, 200);
    let doc: Value = serde_json::from_slice(&answer.body).unwrap();
    let names: Vec<&str> = doc["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, FIVE);
}
