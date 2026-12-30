//! Tests for `start: root | workspace | <folder>`, `agentWorktrees`, `rootPhases`,
//! `start: root` refusals (including per-board override), and root file-edit flagging (ts-0378-hc; 0.4, revision 22).

use collide_core::adapter::AgentAdapter;
use collide_core::agent::{AgentEvent, ToolKind};
use collide_core::domain::{ArmRef, CachedTask, Provenance, TrustLevel};
use collide_core::engine::{
    Engine, RunRequest, flag_root_file_edit, resolve_start, resolve_start_dir,
};
use collide_core::item::Category;
use collide_core::pack::{PackManifest, StartAt};
use collide_core::testing::{FakeAdapter, FakeHookRunner, FakeProvider, fake_task};
use collide_core::workflow::Workflow;
use collide_core::workflow_check::{WorkflowError, validate};
use collide_core::yaml::load_yaml;
use serde_json::json;
use std::collections::BTreeMap;

fn cached_task(id: &str, trust: TrustLevel) -> CachedTask {
    CachedTask {
        source: "fake".into(),
        task: fake_task(id, "Test task", "todo", Category::Backlog),
        category: Category::Ready,
        provenance: Provenance {
            author: Some(match trust {
                TrustLevel::Trusted => "owner".into(),
                TrustLevel::Untrusted => "stranger".into(),
            }),
            trust,
        },
    }
}

fn load_pack(yaml: &str) -> PackManifest {
    load_yaml(yaml.as_bytes(), "test-pack").unwrap()
}

fn request(
    task: CachedTask,
    workflow: &str,
    experiment: Option<ArmRef>,
    start_override: Option<StartAt>,
) -> RunRequest {
    RunRequest {
        tasks: vec![task],
        workflow: workflow.into(),
        line: "main".into(),
        launch: BTreeMap::new(),
        profile: None,
        adoption: None,
        experiment,
        start_override,
    }
}

fn make_engine<'a>(
    adapter: &'a FakeAdapter,
    hooks: &'a FakeHookRunner,
    provider: &'a FakeProvider,
) -> Engine<'a> {
    Engine {
        adapters: BTreeMap::from([("claude".into(), adapter as &dyn AgentAdapter)]),
        hooks,
        provider,
    }
}

fn preview_errors(
    pack: &PackManifest,
    workflow_name: &str,
    req: &RunRequest,
) -> String {
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = make_engine(&adapter, &hooks, &provider);
    let wf = &pack.workflows[workflow_name];
    let packs = BTreeMap::from([("demo".to_string(), pack.clone())]);
    engine
        .preview(req, wf, &packs)
        .expect_err("preview should refuse")
        .into_iter()
        .map(|e| e.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

// ---- starts -------------------------------------------------------------------------------------------------------

#[test]
fn agent_worktrees_defaults_to_root_and_warns_for_persons_checkout() {
    let pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  lead: { agent: claude, model: strong }
prompts:
  session: briefs/session.md.j2
workflows:
  session:
    agentWorktrees: true
    phases:
      lead: { role: lead, prompt: session }
"#,
    );
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = make_engine(&adapter, &hooks, &provider);
    let wf = &pack.workflows["session"];
    let packs = BTreeMap::from([("demo".to_string(), pack.clone())]);
    let req = request(cached_task("fake-0001", TrustLevel::Trusted), "demo/session", None, None);

    let preview = engine.preview(&req, wf, &packs).unwrap();
    assert_eq!(preview.starts.len(), 1);
    assert_eq!(preview.starts[0].phase, "lead");
    assert_eq!(preview.starts[0].start, StartAt::Root);
    assert_eq!(
        resolve_start_dir(&preview.starts[0].start, "/repo", "/ws/run-1"),
        "/repo"
    );
    assert!(
        preview
            .warnings
            .iter()
            .any(|w| w.contains("person's checkout") && w.contains("lead")),
        "expected person's checkout warning, got: {:?}",
        preview.warnings
    );
    assert_eq!(preview.starts[0].warning, preview.warnings.first().cloned());
    assert_eq!(wf.root_phases(), 1);
}

#[test]
fn default_workflow_starts_in_workspace_without_warning() {
    let pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  builder: { agent: claude, model: fast }
prompts:
  build: briefs/build.md.j2
workflows:
  quick:
    phases:
      build: { role: builder, prompt: build }
"#,
    );
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = make_engine(&adapter, &hooks, &provider);
    let wf = &pack.workflows["quick"];
    let packs = BTreeMap::from([("demo".to_string(), pack.clone())]);
    let req = request(cached_task("fake-0001", TrustLevel::Trusted), "demo/quick", None, None);

    let preview = engine.preview(&req, wf, &packs).unwrap();
    assert_eq!(preview.starts.len(), 1);
    assert_eq!(preview.starts[0].phase, "build");
    assert_eq!(preview.starts[0].start, StartAt::Workspace);
    assert_eq!(
        resolve_start_dir(&preview.starts[0].start, "/repo", "/ws/run-1"),
        "/ws/run-1"
    );
    assert!(preview.warnings.is_empty());
    assert!(preview.starts[0].warning.is_none());
}

#[test]
fn folder_start_resolves_to_folder_under_line_root_without_warning() {
    let pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  web: { agent: claude, model: fast, start: packages/web }
prompts:
  build: briefs/build.md.j2
workflows:
  web_work:
    phases:
      build: { role: web, prompt: build }
"#,
    );
    let provider = FakeProvider::new();
    let hooks = FakeHookRunner::new();
    let adapter = FakeAdapter::new(Vec::new());
    let engine = make_engine(&adapter, &hooks, &provider);
    let wf = &pack.workflows["web_work"];
    let packs = BTreeMap::from([("demo".to_string(), pack.clone())]);
    let req = request(
        cached_task("fake-0001", TrustLevel::Trusted),
        "demo/web_work",
        None,
        None,
    );

    let preview = engine.preview(&req, wf, &packs).unwrap();
    assert_eq!(preview.starts.len(), 1);
    assert_eq!(preview.starts[0].phase, "build");
    assert_eq!(preview.starts[0].start, StartAt::Folder("packages/web".into()));
    assert_eq!(
        resolve_start_dir(&preview.starts[0].start, "/repo", "/ws/run-1"),
        "/repo/packages/web"
    );
    assert!(preview.warnings.is_empty());
}

#[test]
fn invalid_start_values_and_zero_root_phases_are_rejected() {
    assert!(StartAt::parse("").is_err());
    assert!(StartAt::parse("   ").is_err());
    assert!(StartAt::parse("/abs/path").is_err());
    assert!(StartAt::parse("../escape").is_err());
    assert!(StartAt::parse("a/../b").is_err());
    assert_eq!(StartAt::parse("root").unwrap(), StartAt::Root);
    assert_eq!(StartAt::parse("workspace").unwrap(), StartAt::Workspace);
    assert_eq!(
        StartAt::parse("packages/web/").unwrap(),
        StartAt::Folder("packages/web".into())
    );
    assert_eq!(
        resolve_start(
            &load_yaml::<Workflow>(
                b"agentWorktrees: true\nrootPhases: 2\nphases:\n  a: { role: r, prompt: p }\n",
                "wf"
            )
            .unwrap(),
            &load_pack(
                "apiVersion: collide/v0\nname: d\nrequires: { agents: [claude] }\nroles:\n  r: { agent: claude }\n"
            )
            .roles["r"],
            Some(&StartAt::Workspace),
        ),
        StartAt::Workspace
    );
    let zero_wf: Workflow = load_yaml(
        b"rootPhases: 0\nphases:\n  a: { role: r, prompt: p }\n",
        "zero",
    )
    .unwrap();
    assert!(validate(&zero_wf).unwrap_err().contains(&WorkflowError::ZeroRootPhases));
}

#[test]
fn start_at_parse_normalizes_dot_segments() {
    assert_eq!(StartAt::parse(".").unwrap(), StartAt::Root);
    assert_eq!(StartAt::parse("./").unwrap(), StartAt::Root);
    assert_eq!(StartAt::parse("./.").unwrap(), StartAt::Root);
    assert_eq!(StartAt::parse(".\\.").unwrap(), StartAt::Root);
    assert_eq!(StartAt::parse("././").unwrap(), StartAt::Root);
    assert_eq!(
        StartAt::parse("./src").unwrap(),
        StartAt::Folder("src".into())
    );
    assert_eq!(
        StartAt::parse("packages/./app").unwrap(),
        StartAt::Folder("packages/app".into())
    );
    assert!(StartAt::parse("a//b").is_err());
    assert!(StartAt::parse("a/../b").is_err());
}

// ---- refusals -----------------------------------------------------------------------------------------------------

#[test]
fn start_root_is_refused_for_read_only_role_and_override() {
    let direct_pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  reviewer: { agent: claude, readOnly: true, start: root }
prompts:
  review: briefs/review.md.j2
workflows:
  review:
    phases:
      review: { role: reviewer, prompt: review }
"#,
    );
    let direct_err = preview_errors(
        &direct_pack,
        "review",
        &request(cached_task("fake-0001", TrustLevel::Trusted), "demo/review", None, None),
    );
    assert!(direct_err.contains("readOnly"), "{direct_err}");

    let override_pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  reviewer: { agent: claude, readOnly: true }
prompts:
  review: briefs/review.md.j2
workflows:
  review:
    phases:
      review: { role: reviewer, prompt: review }
"#,
    );
    let override_err = preview_errors(
        &override_pack,
        "review",
        &request(
            cached_task("fake-0001", TrustLevel::Trusted),
            "demo/review",
            None,
            Some(StartAt::Root),
        ),
    );
    assert!(override_err.contains("readOnly"), "{override_err}");
    assert!(override_err.contains("per-board override"), "{override_err}");
}

#[test]
fn start_root_is_refused_for_experiment_arm_and_override() {
    let arm = ArmRef {
        experiment: "exp-1".into(),
        arm: "treatment".into(),
    };
    let direct_pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  lead: { agent: claude, start: root }
prompts:
  build: briefs/build.md.j2
workflows:
  build:
    phases:
      build: { role: lead, prompt: build }
"#,
    );
    let direct_err = preview_errors(
        &direct_pack,
        "build",
        &request(
            cached_task("fake-0001", TrustLevel::Trusted),
            "demo/build",
            Some(arm.clone()),
            None,
        ),
    );
    assert!(direct_err.contains("experiment arm"), "{direct_err}");

    let override_pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  builder: { agent: claude }
prompts:
  build: briefs/build.md.j2
workflows:
  build:
    phases:
      build: { role: builder, prompt: build }
"#,
    );
    let override_err = preview_errors(
        &override_pack,
        "build",
        &request(
            cached_task("fake-0001", TrustLevel::Trusted),
            "demo/build",
            Some(arm),
            Some(StartAt::Root),
        ),
    );
    assert!(override_err.contains("experiment arm"), "{override_err}");
    assert!(override_err.contains("per-board override"), "{override_err}");
}

#[test]
fn start_root_is_refused_for_untrusted_author_and_override() {
    let direct_pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  lead: { agent: claude, start: root }
prompts:
  build: briefs/build.md.j2
workflows:
  build:
    phases:
      build: { role: lead, prompt: build }
"#,
    );
    let direct_err = preview_errors(
        &direct_pack,
        "build",
        &request(
            cached_task("fake-0001", TrustLevel::Untrusted),
            "demo/build",
            None,
            None,
        ),
    );
    assert!(direct_err.contains("untrusted author"), "{direct_err}");

    let override_pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  builder: { agent: claude }
prompts:
  build: briefs/build.md.j2
workflows:
  build:
    phases:
      build: { role: builder, prompt: build }
"#,
    );
    let override_err = preview_errors(
        &override_pack,
        "build",
        &request(
            cached_task("fake-0001", TrustLevel::Untrusted),
            "demo/build",
            None,
            Some(StartAt::Root),
        ),
    );
    assert!(override_err.contains("untrusted author"), "{override_err}");
    assert!(override_err.contains("per-board override"), "{override_err}");
}

#[test]
fn start_root_is_refused_for_sandbox_phase() {
    let pack = load_pack(
        r#"
apiVersion: collide/v0
name: demo
requires: { agents: [claude] }
roles:
  builder: { agent: claude, start: root }
prompts:
  build: briefs/build.md.j2
workflows:
  build:
    phases:
      build:
        role: builder
        prompt: build
        sandbox: { models: [strong] }
"#,
    );
    let err = preview_errors(
        &pack,
        "build",
        &request(cached_task("fake-0001", TrustLevel::Trusted), "demo/build", None, None),
    );
    assert!(err.contains("sandbox phase"), "{err}");
}

// ---- root file-edit flag ------------------------------------------------------------------------------------------

#[test]
fn agent_edit_of_root_file_outside_worktrees_is_flagged() {
    let worktrees = vec!["/repo/.worktrees/wt-1".to_string()];

    // Absolute edit at root -> flagged.
    let abs_edit = AgentEvent::ToolCall {
        id: "tc-1".into(),
        tool: Some("Edit".into()),
        kind: ToolKind::Edit,
        input: Some(json!({ "file_path": "/repo/src/main.rs" })),
    };
    let flags = flag_root_file_edit(&abs_edit, "/repo", &worktrees);
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0].path, "/repo/src/main.rs");
    assert_eq!(flags[0].tool_call_id, "tc-1");

    // Relative edit at root -> resolved against root and flagged.
    let rel_edit = AgentEvent::ToolCall {
        id: "tc-2".into(),
        tool: Some("Write".into()),
        kind: ToolKind::Edit,
        input: Some(json!({ "file_path": "README.md" })),
    };
    let flags = flag_root_file_edit(&rel_edit, "/repo", &worktrees);
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0].path, "/repo/README.md");

    // Delete and Move targeting root -> flagged.
    let mv = AgentEvent::ToolCall {
        id: "tc-3".into(),
        tool: Some("Move".into()),
        kind: ToolKind::Move,
        input: Some(json!({
            "source": "/repo/.worktrees/wt-1/a.rs",
            "destination": "/repo/a.rs"
        })),
    };
    let flags = flag_root_file_edit(&mv, "/repo", &worktrees);
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0].path, "/repo/a.rs");

    // Edit inside an agent worktree -> not flagged.
    let wt_edit = AgentEvent::ToolCall {
        id: "tc-4".into(),
        tool: Some("Edit".into()),
        kind: ToolKind::Edit,
        input: Some(json!({ "file_path": "/repo/.worktrees/wt-1/src/lib.rs" })),
    };
    assert!(flag_root_file_edit(&wt_edit, "/repo", &worktrees).is_empty());

    // Edit outside root (and prefix-trap `/repo2`) -> not flagged.
    let outside = AgentEvent::ToolCall {
        id: "tc-5".into(),
        tool: Some("Edit".into()),
        kind: ToolKind::Edit,
        input: Some(json!({ "file_path": "/repo2/src/lib.rs" })),
    };
    assert!(flag_root_file_edit(&outside, "/repo", &worktrees).is_empty());

    // Read tool call at root -> not flagged.
    let read = AgentEvent::ToolCall {
        id: "tc-6".into(),
        tool: Some("Read".into()),
        kind: ToolKind::Read,
        input: Some(json!({ "file_path": "/repo/src/main.rs" })),
    };
    assert!(flag_root_file_edit(&read, "/repo", &worktrees).is_empty());
}
