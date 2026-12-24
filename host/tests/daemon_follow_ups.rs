//! Follow-ups through the daemon (ts-0139-wq; 0.10, Follow-ups; 0.2, Who is asking): an item a run's agent creates goes
//! to the board's private root, in the folder of its run's task's epic, with a `raised-by` link to that task and the
//! run id in `fields.run`, whatever it asked for; Keep (`move`) is for a person; and the `follow-ups` view lists the
//! open ones. The provider is the real built-in `collide/plan` pack from a built bundle, run by `node`.
//!
//! Who is asking is faked at the daemon's process tree: this test's own process reads as the CLI, or as the agent of a
//! run while a test says so. No child process is started. Every path is below the test's own root under `/tmp`, which
//! is also the home. Nothing here touches the user's home, keychain or a real daemon.

mod common;

use collide_core::change::{Actor, ActorKind};
use collide_core::events::EventBody;
use collide_core::owner::{
    RpcError, TaskApplyParams, TaskApplyResult, TaskCreateParams, TaskGetParams, TaskGetResult,
    TaskListResult, code,
};
use collide_core::provider::{ApplyParams, ApplyResult, Task};
use collide_core::state::RunState;
use collide_host::auth::ProcessTree;
use collide_host::board_load::pack_data_dir;
use collide_host::owner_client::{ClientError, OwnerClient};
use collide_host::run_store::RunLaunch;
use collide_host::task_cli::{exit, parse_task};
use collide_host::task_daemon::run_with;
use common::StopsAtThisTest;
use common::plan_rig::{EPIC, Rig, list_until, rig_with, rpc, task, trust};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const PLANNING: &str = ".collide/planning";
const RUN: &str = "run-follow-1";
/// The task the run works on, in epic `ep-002-bb`, and a task in epic `ep-001-aa` that no run works on.
const RUN_TASK: &str = "ts-0002-bb";
const OTHER_TASK: &str = "ts-0001-aa";
const EPIC_TWO: &str = "---\nid: ep-002-bb\nkind: epic\nstatus: active\ntitle: \"Made-up second epic\"\n\
                        owners: []\nlinks: []\n---\n";

/// The tree the other daemon tests use, which stops at this test's process (so the test reads as the CLI), except that
/// this test's process is the agent of the run `agent` holds, while it holds one, or the app while `app` is set.
struct AskerTree {
    inner: StopsAtThisTest,
    agent: Arc<Mutex<Option<String>>>,
    app: Arc<AtomicBool>,
}

impl ProcessTree for AskerTree {
    fn parent(&self, pid: u32) -> Option<u32> {
        self.inner.parent(pid)
    }

    fn run_marker(&self, pid: u32) -> Option<String> {
        if pid == std::process::id() {
            return self.agent.lock().unwrap().clone();
        }
        self.inner.run_marker(pid)
    }

    fn is_desk(&self, pid: u32) -> bool {
        self.inner.is_desk(pid)
    }

    fn is_app(&self, pid: u32) -> bool {
        (pid == std::process::id() && self.app.load(Ordering::SeqCst)) || self.inner.is_app(pid)
    }
}

struct World {
    rig: Rig,
    board: String,
    agent: Arc<Mutex<Option<String>>>,
    app: Arc<AtomicBool>,
}

/// A trusted board over a repository with two epics, a task in each, and the run `RUN` working on `RUN_TASK`.
fn world() -> World {
    let agent = Arc::new(Mutex::new(None));
    let app = Arc::new(AtomicBool::new(false));
    let (tree, flag) = (agent.clone(), app.clone());
    let rig = rig_with("daemon-follow-ups", move |options| {
        options.process_tree = Some(Arc::new(AskerTree {
            inner: StopsAtThisTest::new(),
            agent: tree,
            app: flag,
        }));
    });
    rig.write(&format!("{PLANNING}/epics/ep-001-aa-alpha/epic.md"), EPIC);
    rig.write(
        &format!("{PLANNING}/epics/ep-002-bb-beta/epic.md"),
        EPIC_TWO,
    );
    for (epic, id) in [
        ("ep-001-aa-alpha", OTHER_TASK),
        ("ep-002-bb-beta", RUN_TASK),
    ] {
        rig.write(
            &format!("{PLANNING}/epics/{epic}/tasks/{id}-work.md"),
            &task(id),
        );
    }
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "the plan source lists", |list| {
        !list.refreshing && list.tasks.len() == 4
    });
    let world = World {
        rig,
        board,
        agent,
        app,
    };
    world.record_run(RUN, &format!("plan:{RUN_TASK}"));
    world
}

impl World {
    /// Records that `run` is on the task `key`, as a launch does.
    fn record_run(&self, run: &str, key: &str) {
        let actor = Actor {
            kind: ActorKind::Workflow,
            run: Some(run.to_string()),
            phase: None,
        };
        self.rig
            .daemon
            .phases()
            .append_event(
                actor,
                EventBody::RunTransition {
                    run: run.to_string(),
                    from: None,
                    to: RunState::Running {},
                },
            )
            .unwrap();
        let linked = self
            .rig
            .daemon
            .store()
            .set_run_launch(
                run,
                &RunLaunch {
                    board: Some(self.board.clone()),
                    tasks: vec![collide_core::owner::RunTaskRef {
                        key: key.to_string(),
                        status: "doing".to_string(),
                        title: None,
                    }],
                    line: "main".to_string(),
                    workflow: "collide/quick".to_string(),
                },
            )
            .unwrap();
        assert!(linked, "{run} has a run.transition before it is linked");
    }

    /// The connections made from now on are the agent of `run`, or the CLI when `None`.
    fn ask_as(&self, run: Option<&str>) {
        *self.agent.lock().unwrap() = run.map(str::to_string);
    }

    /// The connections made from now on are the app's.
    fn as_the_app(&self) {
        self.app.store(true, Ordering::SeqCst);
    }

    fn private_root(&self) -> PathBuf {
        let data_root = self.rig.daemon.paths().runs_dir.with_file_name("pack-data");
        pack_data_dir(&data_root, &self.board, "collide/plan")
            .unwrap()
            .join("planning")
    }

    fn apply(&self, apply: ApplyParams) -> Result<TaskApplyResult, RpcError> {
        rpc(
            &self.rig,
            "task.apply",
            &TaskApplyParams {
                board: self.board.clone(),
                source: Some("plan".to_string()),
                apply,
                commit: false,
            },
        )
    }

    /// A `create` on the plan source through `task.apply`, with the args `with` names and text for the section an
    /// agent's item must fill.
    fn create(&self, mut with: Value) -> Result<TaskApplyResult, RpcError> {
        let section = match with["kind"].as_str() {
            Some("question") => "question",
            Some("proposal") => return self.create_as_sent(with),
            _ => "goal",
        };
        with[section] = json!("Seen on the way");
        self.create_as_sent(with)
    }

    fn create_as_sent(&self, with: Value) -> Result<TaskApplyResult, RpcError> {
        self.apply(ApplyParams {
            actor: None,
            op: "create".to_string(),
            id: None,
            args: args(with),
            version: None,
            checkout: None,
        })
    }

    fn list(&self, view: &str) -> TaskListResult {
        rpc(
            &self.rig,
            "task.list",
            &json!({ "board": self.board, "view": { "type": "named", "name": view } }),
        )
        .unwrap()
    }
}

fn args(value: Value) -> BTreeMap<String, Value> {
    serde_json::from_value(value).unwrap()
}

fn made(answer: Result<TaskApplyResult, RpcError>) -> (Task, String) {
    let result = answer.unwrap().result.expect("applied, not queued");
    let ApplyResult::Ok { task, version, .. } = result else {
        panic!("not applied: {result:?}")
    };
    (task, version)
}

fn links_of(task: &Task) -> Vec<(String, String)> {
    task.links
        .iter()
        .map(|link| (link.link_type.clone(), link.to.clone()))
        .collect()
}

fn pair(link_type: &str, to: &str) -> (String, String) {
    (link_type.to_string(), to.to_string())
}

fn status(world: &World) -> String {
    world.rig.repo.git(&["status", "--porcelain", "-uall"])
}

fn ids(list: &TaskListResult) -> Vec<String> {
    list.tasks
        .iter()
        .filter_map(|task| task.key.strip_prefix("plan:").map(str::to_string))
        .collect()
}

// ---- the create rule ----------------------------------------------------------------------------------------------

#[test]
fn a_create_from_a_runs_agent_goes_private_in_its_tasks_epic_with_raised_by_and_run() {
    let world = world();
    world.ask_as(Some(RUN));

    // It asks for the shared root, another epic, another run and another raised-by: none is trusted.
    let (task, _) = made(world.create(json!({
        "kind": "task", "epic": "ep-001-aa", "title": "Found on the way", "root": "shared", "seed": 1,
        "raisedBy": OTHER_TASK, "run": "run-forged",
    })));

    assert!(
        task.path.as_deref().unwrap().starts_with("private:"),
        "{:?}",
        task.path
    );
    assert_eq!(
        links_of(&task),
        [pair("part-of", "ep-002-bb"), pair("raised-by", RUN_TASK)]
    );
    assert_eq!(task.fields.get("run"), Some(&json!(RUN)));
    let folder = world.private_root().join("epics/ep-002-bb/tasks");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
    assert_eq!(status(&world), "", "nothing in the repository");
}

#[test]
fn task_create_from_a_runs_agent_is_shaped_the_same_way() {
    let world = world();
    world.ask_as(Some(RUN));

    let answer: TaskApplyResult = rpc(
        &world.rig,
        "task.create",
        &TaskCreateParams {
            board: world.board.clone(),
            title: "Found by create".to_string(),
            kind: Some("question".to_string()),
            epic: Some("ep-001-aa".to_string()),
            seed: Some(1),
            root: Some("shared".to_string()),
            args: BTreeMap::from([("question".to_string(), json!("Which one?"))]),
            checkout: None,
        },
    )
    .unwrap();

    let Some(ApplyResult::Ok { task, .. }) = answer.result else {
        panic!("not applied: {answer:?}")
    };
    assert!(task.path.as_deref().unwrap().starts_with("private:"));
    assert_eq!(
        links_of(&task),
        [pair("part-of", "ep-002-bb"), pair("raised-by", RUN_TASK)]
    );
    assert_eq!(task.fields.get("run"), Some(&json!(RUN)));
}

#[test]
fn a_run_whose_task_is_not_in_the_planning_source_writes_run_and_no_raised_by() {
    let world = world();
    world.record_run("run-scratch", "scratch:abc");
    world.record_run("run-gone", "plan:ts-9999-zz");
    for run in ["run-scratch", "run-gone", "run-unknown"] {
        world.ask_as(Some(run));

        let (task, _) = made(world.create(json!({
            "kind": "task", "epic": "ep-001-aa", "title": format!("From {run}"), "seed": 1, "raisedBy": OTHER_TASK,
        })));

        // The epic it asked for is kept: there is no run task to take one from.
        assert_eq!(links_of(&task), [pair("part-of", "ep-001-aa")], "{run}");
        assert_eq!(task.fields.get("run"), Some(&json!(run)), "{run}");
        assert!(
            task.path.as_deref().unwrap().starts_with("private:"),
            "{run}"
        );
    }
}

#[test]
fn a_create_from_the_cli_goes_where_it_asks_with_nothing_added() {
    let world = world();
    world.ask_as(None);

    let (shared, _) = made(world.create(json!({
        "kind": "task", "epic": "ep-001-aa", "title": "By hand", "seed": 1,
    })));

    assert!(!shared.path.as_deref().unwrap().starts_with("private:"));
    assert_eq!(links_of(&shared), [pair("part-of", "ep-001-aa")]);
    assert_eq!(shared.fields.get("run"), None);
    assert!(status(&world).contains("by-hand"), "{}", status(&world));

    let (private, _) = made(world.create(json!({
        "kind": "task", "epic": "ep-001-aa", "title": "By hand, private", "root": "private", "seed": 2,
    })));
    assert!(private.path.as_deref().unwrap().starts_with("private:"));
    assert_eq!(links_of(&private), [pair("part-of", "ep-001-aa")]);
    assert_eq!(private.fields.get("run"), None);
}

// ---- Keep ---------------------------------------------------------------------------------------------------------

fn keep_request(id: &str, version: &str) -> ApplyParams {
    ApplyParams {
        actor: None,
        op: "move".to_string(),
        id: Some(id.to_string()),
        args: BTreeMap::new(),
        version: Some(version.to_string()),
        checkout: None,
    }
}

#[test]
fn keep_is_refused_to_a_runs_agent_naming_who_may_and_moves_nothing() {
    let world = world();
    world.ask_as(Some(RUN));
    let (task, version) = made(
        world.create(json!({"kind": "task", "epic": "ep-001-aa", "title": "Mine", "seed": 1})),
    );

    let error = world.apply(keep_request(&task.id, &version)).unwrap_err();

    assert_eq!(error.code, code::NOT_PERMITTED);
    assert!(error.message.contains(RUN), "{}", error.message);
    assert!(
        error.message.contains("the app or the CLI"),
        "{}",
        error.message
    );
    let folder = world.private_root().join("epics/ep-002-bb/tasks");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
    assert_eq!(status(&world), "");
}

#[test]
fn keep_from_the_cli_moves_the_item_to_the_shared_epic_folder_and_commit_holds_exactly_that_file() {
    let world = world();
    world.ask_as(Some(RUN));
    let (task, _) = made(world.create(
        json!({"kind": "question", "epic": "ep-001-aa", "title": "Which one?", "seed": 1}),
    ));
    world.ask_as(None);
    let head = world.rig.repo.git(&["rev-parse", "HEAD"]);
    // A file the commit must not take.
    world.rig.write("elsewhere.txt", "not part of the keep\n");

    let words: Vec<String> = [&format!("plan:{}", task.id), "move", "--commit"]
        .iter()
        .map(|word| word.to_string())
        .collect();
    let command = parse_task(&words).unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let exit_code = run_with(
        world.rig.daemon.paths(),
        &command,
        world.rig.repo.work(),
        &mut out,
        &mut err,
    );

    let err = String::from_utf8(err).unwrap();
    assert_eq!(exit_code, exit::OK, "{err}");
    let kept = format!(
        "{PLANNING}/epics/ep-002-bb-beta/questions/{}-which-one.md",
        task.id
    );
    assert_ne!(
        world.rig.repo.git(&["rev-parse", "HEAD"]),
        head,
        "a commit was made"
    );
    assert_eq!(
        world
            .rig
            .repo
            .git(&["show", "--name-only", "--format=", "HEAD"]),
        kept
    );
    assert_eq!(status(&world), "?? elsewhere.txt");
    assert!(world.rig.repo.work().join(&kept).is_file());
    assert!(
        !world
            .private_root()
            .join("epics/ep-002-bb/questions")
            .read_dir()
            .unwrap()
            .any(|_| true)
    );
    let text = std::fs::read_to_string(world.rig.repo.work().join(&kept)).unwrap();
    assert!(text.contains(&format!("run: \"{RUN}\"")), "{text}");
    assert!(text.contains(&format!("to: {RUN_TASK}")), "{text}");
}

// ---- the view -----------------------------------------------------------------------------------------------------

#[test]
fn the_follow_ups_view_lists_open_private_items_with_a_raised_by_link_and_no_other() {
    let world = world();
    world.ask_as(Some(RUN));
    let (open, _) = made(
        world.create(json!({"kind": "task", "epic": "ep-001-aa", "title": "Open one", "seed": 1})),
    );
    let (later, _) =
        made(world.create(
            json!({"kind": "question", "epic": "ep-001-aa", "title": "Open two", "seed": 2}),
        ));
    let (dropped, dropped_version) =
        made(world.create(
            json!({"kind": "task", "epic": "ep-001-aa", "title": "Dropped one", "seed": 3}),
        ));
    let (kept, kept_version) = made(
        world.create(json!({"kind": "task", "epic": "ep-001-aa", "title": "Kept one", "seed": 4})),
    );
    world.ask_as(None);
    let (by_hand, _) = made(world.create(json!({
        "kind": "task", "epic": "ep-001-aa", "title": "By hand", "root": "private", "seed": 5,
    })));
    let status_write = ApplyParams {
        actor: None,
        op: "setStatus".to_string(),
        id: Some(dropped.id.clone()),
        args: args(json!({"status": "dropped"})),
        version: Some(dropped_version),
        checkout: None,
    };
    world.apply(status_write).unwrap();
    world.apply(keep_request(&kept.id, &kept_version)).unwrap();

    let list = list_until(
        &world.rig,
        &world.board,
        "all seven items are listed",
        |list| !list.refreshing && list.tasks.len() == 9,
    );
    assert_eq!(list.tasks.len(), 9);
    let mut found = ids(&world.list("collide/plan/follow-ups"));
    found.sort();
    let mut expected = vec![open.id.clone(), later.id.clone()];
    expected.sort();
    assert_eq!(
        found, expected,
        "not {}, {}, {}",
        dropped.id, kept.id, by_hand.id
    );
    assert_eq!(
        ids(&world.list("follow-ups")).len(),
        2,
        "its bare name finds it too"
    );
}

// ---- a run's own token (ts-0264-aa) ---------------------------------------------------------------------------------

/// What the daemon writes for a live run (`FileRuns`, tested with real runs in `adapters/claude/scrub.rs`): the file
/// `token` in the run's folder, mode 0600. These runs are recorded without a phase, so the test writes it.
const RUN_TOKEN: &str = "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a";

impl World {
    fn token_file(&self) -> PathBuf {
        self.rig.daemon.paths().runs_dir.join(RUN).join("token")
    }

    fn give_run_a_token(&self) {
        std::fs::create_dir_all(self.token_file().parent().unwrap()).unwrap();
        std::fs::write(self.token_file(), RUN_TOKEN).unwrap();
        std::fs::set_permissions(self.token_file(), std::fs::Permissions::from_mode(0o600))
            .unwrap();
    }

    /// A connection signed in with the run's token. Its process tree reads as the CLI, because `ask_as` says none.
    fn as_run_token(&self) -> Result<OwnerClient, ClientError> {
        OwnerClient::connect_with_token(self.rig.daemon.paths(), "token-test", false, RUN_TOKEN)
    }

    fn apply_on(
        &self,
        client: &mut OwnerClient,
        apply: ApplyParams,
    ) -> Result<TaskApplyResult, ClientError> {
        client.call(
            "task.apply",
            &TaskApplyParams {
                board: self.board.clone(),
                source: Some("plan".to_string()),
                apply,
                commit: false,
            },
            Some(std::time::Duration::from_secs(60)),
        )
    }
}

#[test]
fn a_connection_with_a_runs_token_is_that_runs_agent_though_its_tree_says_the_cli() {
    let world = world();
    world.ask_as(None);
    world.give_run_a_token();

    let mut client = world.as_run_token().expect("the run's token signs in");

    assert_eq!(client.actor().kind, ActorKind::Agent);
    assert_eq!(client.actor().run.as_deref(), Some(RUN));
    let answer = world
        .apply_on(
            &mut client,
            ApplyParams {
                actor: None,
                op: "create".to_string(),
                id: None,
                args: args(json!({"kind": "task", "epic": "ep-001-aa", "title": "From a token", "goal": "Seen", "seed": 1})),
                version: None,
                checkout: None,
            },
        )
        .unwrap();
    let (task, version) = made(Ok(answer));
    assert_eq!(task.fields.get("run"), Some(&json!(RUN)));
    // Keep is for a person, and the token does not make one.
    let error = match world.apply_on(&mut client, keep_request(&task.id, &version)) {
        Err(ClientError::Rpc(error)) => error,
        other => panic!("Keep was not refused: {other:?}"),
    };
    assert_eq!(error.code, code::NOT_PERMITTED);
}

#[test]
fn the_owners_token_still_reads_the_tree_when_a_run_has_a_token() {
    let world = world();
    world.ask_as(None);
    world.give_run_a_token();

    let client = OwnerClient::connect(world.rig.daemon.paths(), "owner-test").unwrap();

    assert_eq!(client.actor().kind, ActorKind::Person);
}

#[test]
fn a_runs_token_is_refused_once_its_file_is_gone() {
    let world = world();
    world.give_run_a_token();
    assert!(world.as_run_token().is_ok());

    std::fs::remove_file(world.token_file()).unwrap();

    match world.as_run_token() {
        Err(ClientError::Rpc(error)) => assert_eq!(error.code, code::TOKEN_REFUSED),
        other => panic!("an ended run's token was taken: {:?}", other.map(|_| ())),
    }
}

/// `collide task create` as the process a run's agent starts: `COLLIDE_RUN` set, the owner's token file out of reach
/// and the lock file impossible to open, as the run's sandbox leaves them. A daemon answers on the socket. `words` are
/// the words after `collide task create`. The returned folders are given back when the caller is done with them.
fn create_as_a_runs_process(world: &World, words: &[&str]) -> std::process::Output {
    world.ask_as(None);
    world.give_run_a_token();
    let paths = world.rig.daemon.paths().clone();
    std::fs::set_permissions(&paths.token_file, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::create_dir(&paths.lock_file).unwrap();
    let root = world.rig.repo.root();
    let output = common::detached::Detached::start(
        root,
        Command::new(env!("CARGO_BIN_EXE_collide"))
            .args(["task", "create"])
            .args(words)
            .current_dir(world.rig.repo.work())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", root.path())
            .env("COLLIDE_DAEMON_ROOT", root.path())
            .env("COLLIDE_RUN", RUN),
    )
    .wait();
    // Give the folders back, so the root is removed.
    std::fs::set_permissions(&paths.token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    output
}

#[test]
fn collide_task_create_in_a_run_files_the_item_as_the_runs_agent() {
    let world = world();
    let output = create_as_a_runs_process(
        &world,
        &["Found on the way", "goal=The list is cut", "epic=ep-001-aa"],
    );

    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert_eq!(output.status.code(), Some(0), "{stdout}{stderr}");
    let folder = world.private_root().join("epics/ep-002-bb/tasks");
    let made: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().collect();
    assert_eq!(
        made.len(),
        1,
        "one item, in the run's task's epic: {stdout}{stderr}"
    );
    let text = std::fs::read_to_string(made[0].path()).unwrap();
    assert!(text.contains(&format!("run: \"{RUN}\"")), "{text}");
    assert!(text.contains("## Goal\n\nThe list is cut\n"), "{text}");
    assert_eq!(status(&world), "", "nothing in the repository");
}

#[test]
fn collide_task_create_with_no_goal_in_a_run_files_nothing_and_says_what_to_add() {
    let world = world();
    let output = create_as_a_runs_process(&world, &["Found on the way", "epic=ep-001-aa"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains("goal="), "{stderr}");
    assert!(!world.private_root().join("epics").exists());
}

#[test]
fn a_persons_create_with_a_title_alone_is_made() {
    let world = world();
    world.ask_as(None);

    let (task, _) = made(world.create_as_sent(json!({
        "kind": "task", "epic": "ep-001-aa", "title": "Only a title",
    })));

    assert_eq!(task.title, "Only a title");
}

#[test]
fn collide_task_create_with_suggest_in_a_run_writes_it_as_sent() {
    let world = world();
    let output = create_as_a_runs_process(
        &world,
        &[
            "Fold me",
            "kind=task",
            "epic=ep-001-aa",
            "goal=Seen on the way",
            "suggest=fold:ts-0194-fo",
        ],
    );

    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert_eq!(output.status.code(), Some(0), "{stdout}{stderr}");
    let folder = world.private_root().join("epics/ep-002-bb/tasks");
    let made: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().collect();
    assert_eq!(made.len(), 1, "{stdout}{stderr}");
    let text = std::fs::read_to_string(made[0].path()).unwrap();
    assert!(text.contains("suggest: \"fold:ts-0194-fo\"\n"), "{text}");
    assert!(text.contains(&format!("run: \"{RUN}\"")), "{text}");
    assert_eq!(status(&world), "", "nothing in the repository");
}

#[test]
fn collide_task_create_with_a_bad_suggest_in_a_run_files_nothing_and_names_the_forms() {
    let world = world();
    let output = create_as_a_runs_process(
        &world,
        &[
            "Bad",
            "goal=Seen",
            "kind=task",
            "epic=ep-001-aa",
            "suggest=maybe",
        ],
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_ne!(output.status.code(), Some(0), "{stderr}");
    assert!(
        stderr.contains("keep, fold:<id>, carry or dismiss"),
        "{stderr}"
    );
    assert!(!world.private_root().join("epics").exists());
}

// ---- Fold (ts-0272-ru) ----------------------------------------------------------------------------------------------

const SOURCE_FILE: &str = ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-work.md";
const TARGET_FILE: &str = ".collide/planning/epics/ep-002-bb-beta/tasks/ts-0002-bb-work.md";

impl World {
    fn text(&self, rel: &str) -> String {
        std::fs::read_to_string(self.rig.repo.work().join(rel)).unwrap()
    }

    /// The version the daemon last read of the item `id` of the plan source.
    fn version_of(&self, id: &str) -> String {
        let got: TaskGetResult = rpc(
            &self.rig,
            "task.get",
            &TaskGetParams {
                board: self.board.clone(),
                id: format!("plan:{id}"),
                checkout: None,
            },
        )
        .unwrap();
        got.task.expect("the item is listed").version
    }

    /// Folds `OTHER_TASK` into `RUN_TASK`, the task the run works on, at the item's current version.
    fn fold_into_the_runs_task(&self) -> Result<TaskApplyResult, RpcError> {
        self.apply(ApplyParams {
            actor: None,
            op: "fold".to_string(),
            id: Some(OTHER_TASK.to_string()),
            args: args(json!({ "into": RUN_TASK })),
            version: Some(self.version_of(OTHER_TASK)),
            checkout: None,
        })
    }
}

/// Whether `text` has the line a fold writes for `OTHER_TASK`, whatever the day.
fn has_the_fold_line(text: &str) -> bool {
    text.lines().any(|line| {
        line.starts_with("- (folded in ")
            && line.ends_with(&format!(") {OTHER_TASK}: Made-up item"))
    })
}

#[test]
fn fold_is_refused_to_a_runs_agent_naming_the_run_the_op_and_the_item_and_writes_nothing() {
    let world = world();
    world.ask_as(Some(RUN));
    let (source, target) = (world.text(SOURCE_FILE), world.text(TARGET_FILE));
    let events = world.rig.daemon.store().last_seq().unwrap();

    let error = world.fold_into_the_runs_task().unwrap_err();

    assert_eq!(error.code, code::NOT_PERMITTED);
    assert!(error.message.contains(RUN), "{}", error.message);
    assert!(error.message.contains(OTHER_TASK), "{}", error.message);
    assert!(
        error.message.contains("the app or the CLI"),
        "{}",
        error.message
    );
    assert_eq!(
        error.data,
        Some(json!({"run": RUN, "op": "fold", "item": OTHER_TASK}))
    );
    assert_eq!(world.text(SOURCE_FILE), source);
    assert_eq!(world.text(TARGET_FILE), target);
    assert_eq!(world.rig.daemon.store().last_seq().unwrap(), events);
    assert_eq!(status(&world), "");
}

#[test]
fn fold_from_the_cli_is_applied_with_no_confirmation() {
    let world = world();

    let answer = world.fold_into_the_runs_task().unwrap();

    assert!(answer.confirmation.is_none(), "{answer:?}");
    assert!(
        matches!(answer.result, Some(ApplyResult::Ok { .. })),
        "{answer:?}"
    );
    assert!(has_the_fold_line(&world.text(TARGET_FILE)));
    let source = world.text(SOURCE_FILE);
    assert!(source.contains("status: dropped\n"), "{source}");
    assert!(
        source.contains(&format!("  - {{ type: folded-into, to: {RUN_TASK} }}\n")),
        "{source}"
    );
    assert!(
        source.contains(&format!("reason: \"folded into {RUN_TASK}\"\n")),
        "{source}"
    );
}

#[test]
fn fold_from_the_app_is_applied_with_no_confirmation() {
    let world = world();
    world.as_the_app();

    let answer = world.fold_into_the_runs_task().unwrap();

    assert!(answer.confirmation.is_none(), "{answer:?}");
    assert!(
        matches!(answer.result, Some(ApplyResult::Ok { .. })),
        "{answer:?}"
    );
    assert!(has_the_fold_line(&world.text(TARGET_FILE)));
}

#[test]
fn a_fold_into_the_task_of_a_live_run_changes_nothing_in_the_run() {
    let world = world();
    // The run's own checkout, with a live phase in it: the fold writes in the main checkout, which is not busy.
    let checkout = world.rig.home().join("run-checkout");
    std::fs::create_dir_all(&checkout).unwrap();
    std::fs::write(checkout.join("work.txt"), "the run's work\n").unwrap();
    let live = world.rig.daemon.live_phases();
    live.started(RUN, &checkout.canonicalize().unwrap(), false);
    let store = world.rig.daemon.store();
    let run_before = store.run(RUN).unwrap();
    let state_before = world.rig.daemon.phases().run_state(RUN);
    let seq_before = store.last_seq().unwrap();

    let answer = world.fold_into_the_runs_task().unwrap();

    assert!(
        matches!(answer.result, Some(ApplyResult::Ok { .. })),
        "applied, not queued: {answer:?}"
    );
    assert!(has_the_fold_line(&world.text(TARGET_FILE)));
    // The run's record, its state and its checkout are as they were.
    assert_eq!(store.run(RUN).unwrap(), run_before);
    assert_eq!(world.rig.daemon.phases().run_state(RUN), state_before);
    assert_eq!(
        std::fs::read_to_string(checkout.join("work.txt")).unwrap(),
        "the run's work\n"
    );
    assert_eq!(std::fs::read_dir(&checkout).unwrap().count(), 1);
    // The events the fold adds are the two items' changes, made by the person: none is the run's own.
    let added = store.events_since(seq_before).unwrap();
    assert!(!added.is_empty(), "the fold is recorded");
    for event in &added {
        assert!(
            matches!(
                event.body,
                EventBody::TaskChanged { .. } | EventBody::TaskWritten { .. }
            ),
            "{event:?}"
        );
        assert_eq!(event.actor.run, None, "{event:?}");
    }
    live.ended(RUN);
}

// ---- wait -----------------------------------------------------------------------------------------------------------

/// A `setStatus` or `wait` on the plan item `id`, with the args `with` names, applied as whoever `ask_as` set.
fn on_item(world: &World, op: &str, id: &str, with: Value) -> (Task, String) {
    let listed: TaskListResult =
        rpc(&world.rig, "task.list", &json!({ "board": world.board })).unwrap();
    let key = format!("plan:{id}");
    let version = listed
        .tasks
        .iter()
        .find(|task| task.key == key)
        .unwrap()
        .version
        .clone();
    made(world.apply(ApplyParams {
        actor: None,
        op: op.to_string(),
        id: Some(id.to_string()),
        args: args(with),
        version: Some(version),
        checkout: None,
    }))
}

fn field(task: &Task, key: &str) -> Option<String> {
    task.fields
        .get(key)
        .and_then(|value| value.as_str().map(str::to_string))
}

#[test]
fn a_runs_agent_may_call_wait_and_its_pair_is_kept_by_the_move_to_review_that_ends_its_run() {
    let world = world();
    on_item(&world, "setStatus", RUN_TASK, json!({"status": "active"}));
    world.ask_as(Some(RUN));

    let (task, _) = on_item(
        &world,
        "wait",
        RUN_TASK,
        json!({"waiting": "person", "clears": "Merge the pull request"}),
    );
    assert_eq!(field(&task, "waiting").as_deref(), Some("person"));
    assert_eq!(
        field(&task, "clears").as_deref(),
        Some("Merge the pull request")
    );
    assert_eq!(
        field(&task, "waiting_by").as_deref(),
        Some(format!("run {RUN}").as_str())
    );

    // The move an `on_end` makes: the same op, as the run, to review.
    let (task, _) = on_item(&world, "setStatus", RUN_TASK, json!({"status": "review"}));
    assert_eq!(task.state.status, "review");
    assert_eq!(field(&task, "waiting").as_deref(), Some("person"));
    assert_eq!(
        field(&task, "clears").as_deref(),
        Some("Merge the pull request")
    );
}

#[test]
fn a_person_sending_a_waiting_item_back_to_active_takes_the_pair_away() {
    let world = world();
    on_item(&world, "setStatus", RUN_TASK, json!({"status": "review"}));
    on_item(
        &world,
        "wait",
        RUN_TASK,
        json!({"waiting": "external", "clears": "The vendor answers"}),
    );

    let (task, _) = on_item(&world, "setStatus", RUN_TASK, json!({"status": "active"}));

    for key in ["waiting", "clears", "waiting_by"] {
        assert_eq!(field(&task, key), None, "{key}");
    }
}

// ---- a run's agent's decision, and suggest (ts-0276-pd) ------------------------------------------------------

const QUESTIONS_TWO: &str = ".collide/planning/epics/ep-002-bb-beta/questions";

/// A question with options, as a run's agent files it, asking for the shared root, another epic and another run.
fn file_a_decision(world: &World) -> (Task, String) {
    world.ask_as(Some(RUN));
    made(world.create(json!({
        "kind": "question", "epic": "ep-001-aa", "title": "Which sample?", "root": "shared", "seed": 1,
        "options": ["Small", "Large"], "recommended": "Small", "run": "run-forged", "raisedBy": OTHER_TASK,
        "suggest": "keep",
    })))
}

#[test]
fn a_runs_agents_question_with_options_is_private_raised_by_its_task_and_leaves_the_task_file_as_it_was()
 {
    let world = world();
    let task_file = world.text(TARGET_FILE);
    let events = world.rig.daemon.store().last_seq().unwrap();

    let (question, _) = file_a_decision(&world);

    assert!(
        question.path.as_deref().unwrap().starts_with("private:"),
        "{:?}",
        question.path
    );
    assert_eq!(question.kind.as_deref(), Some("question"));
    assert_eq!(
        links_of(&question),
        [pair("part-of", "ep-002-bb"), pair("raised-by", RUN_TASK)]
    );
    assert_eq!(question.fields.get("run"), Some(&json!(RUN)));
    assert_eq!(
        question.fields.get("options"),
        Some(&json!(["Small", "Large"]))
    );
    assert_eq!(question.fields.get("recommended"), Some(&json!("Small")));
    // The shared task's file names no link to it, and nothing in the repository changed.
    assert_eq!(world.text(TARGET_FILE), task_file);
    assert!(!task_file.contains(&question.id));
    assert_eq!(status(&world), "");
    let folder = world.private_root().join("epics/ep-002-bb/questions");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 1);
    // The only events it added are the new item's own.
    for event in world.rig.daemon.store().events_since(events).unwrap() {
        assert!(
            !matches!(&event.body, EventBody::TaskWritten { .. }),
            "a private item is written to no file of the repository: {event:?}"
        );
    }
}

#[test]
fn a_runs_agent_writes_suggest_as_sent_for_each_of_the_four_forms() {
    let world = world();
    world.ask_as(Some(RUN));
    let forms = ["keep", "carry", "dismiss", "fold:ts-0194-fo"];

    for (index, form) in forms.iter().enumerate() {
        let (task, _) = made(world.create(json!({
            "kind": "task", "epic": "ep-001-aa", "title": format!("Found {form}"), "seed": index + 1,
            "suggest": form,
        })));
        assert_eq!(task.fields.get("suggest"), Some(&json!(form)), "{form}");
    }

    let folder = world.private_root().join("epics/ep-002-bb/tasks");
    let mut written: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .flatten()
        .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
        .collect();
    written.sort();
    for form in forms {
        let line = format!("suggest: \"{form}\"\n");
        assert_eq!(
            written.iter().filter(|text| text.contains(&line)).count(),
            1,
            "{form}"
        );
    }
    assert_eq!(status(&world), "");
}

#[test]
fn a_runs_agents_bad_suggest_is_refused_naming_the_four_forms() {
    let world = world();
    world.ask_as(Some(RUN));

    let answer = world
        .create(json!({"kind": "task", "epic": "ep-001-aa", "title": "Bad", "seed": 1, "suggest": "maybe"}))
        .unwrap();

    let Some(ApplyResult::Refused { message }) = answer.result else {
        panic!("not refused: {answer:?}")
    };
    assert!(
        message.contains("keep, fold:<id>, carry or dismiss"),
        "{message}"
    );
    assert!(!world.private_root().join("epics").exists());
}

#[test]
fn a_runs_agent_cannot_keep_fold_or_resolve_its_question_and_suggest_changes_none_of_it() {
    let world = world();
    let (question, version) = file_a_decision(&world);
    let file = std::fs::read_dir(world.private_root().join("epics/ep-002-bb/questions"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let before = std::fs::read_to_string(&file).unwrap();

    let keep = world
        .apply(keep_request(&question.id, &version))
        .unwrap_err();
    let fold = world
        .apply(ApplyParams {
            actor: None,
            op: "fold".to_string(),
            id: Some(question.id.clone()),
            args: args(json!({ "into": RUN_TASK })),
            version: Some(version.clone()),
            checkout: None,
        })
        .unwrap_err();
    let resolve = world
        .apply(ApplyParams {
            actor: None,
            op: "resolve".to_string(),
            id: Some(question.id.clone()),
            args: args(json!({ "choice": "Large" })),
            version: Some(version),
            checkout: None,
        })
        .unwrap_err();

    for (name, error) in [("move", keep), ("fold", fold), ("resolve", resolve)] {
        assert_eq!(error.code, code::NOT_PERMITTED, "{name}: {}", error.message);
        assert!(error.message.contains(RUN), "{name}: {}", error.message);
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
    assert_eq!(status(&world), "");
}

#[test]
fn a_person_keeping_the_agents_question_by_hand_moves_it_to_the_task_epics_shared_folder() {
    let world = world();
    let (question, _) = file_a_decision(&world);
    world.ask_as(None);

    let (kept, _) = made(world.apply(keep_request(&question.id, &world.version_of(&question.id))));

    let path = format!("{QUESTIONS_TWO}/{}-which-sample.md", question.id);
    assert_eq!(kept.path.as_deref(), Some(path.as_str()));
    let text = world.text(&path);
    assert!(text.contains("suggest: \"keep\"\n"), "{text}");
    assert!(text.contains(&format!("run: \"{RUN}\"\n")), "{text}");
    assert_eq!(status(&world), format!("?? {path}"));
}

#[test]
fn keep_still_refuses_a_proposal_for_a_person() {
    let world = world();
    world.ask_as(None);
    let (proposal, version) = made(world.create(
        json!({"kind": "proposal", "epic": "ep-001-aa", "title": "A plan", "root": "private", "seed": 1}),
    ));

    let answer = world.apply(keep_request(&proposal.id, &version)).unwrap();

    let Some(ApplyResult::Refused { message }) = answer.result else {
        panic!("not refused: {answer:?}")
    };
    assert!(message.contains("is a proposal"), "{message}");
    assert_eq!(status(&world), "");
}

#[test]
fn a_person_resolving_the_agents_question_in_the_app_keeps_it_beside_the_task_in_the_same_call() {
    let world = world();
    let (question, _) = file_a_decision(&world);
    world.ask_as(None);
    world.as_the_app();

    let answer = world
        .apply(ApplyParams {
            actor: None,
            op: "resolve".to_string(),
            id: Some(question.id.clone()),
            args: args(json!({ "choice": "large" })),
            version: Some(world.version_of(&question.id)),
            checkout: None,
        })
        .unwrap();

    let Some(ApplyResult::Ok { task, files, .. }) = answer.result else {
        panic!("not applied: {answer:?}")
    };
    let path = format!("{QUESTIONS_TWO}/{}-which-sample.md", question.id);
    assert_eq!(files.as_slice(), std::slice::from_ref(&path));
    assert_eq!(task.path.as_deref(), Some(path.as_str()));
    assert_eq!(task.state.status, "resolved");
    let text = world.text(&path);
    assert!(text.contains("status: resolved\n"), "{text}");
    assert!(text.ends_with("## Decision\n\nLarge\n"), "{text}");
    // The shared task's file is still as it was: the link is the question's own.
    assert!(!world.text(TARGET_FILE).contains(&question.id));
    let folder = world.private_root().join("epics/ep-002-bb/questions");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    assert_eq!(status(&world), format!("?? {path}"));
}

#[test]
fn collide_task_create_with_suggest_from_the_cli_is_stored() {
    let world = world();
    world.ask_as(None);
    let words: Vec<String> = [
        "create",
        "Fold me",
        "kind=task",
        "epic=ep-001-aa",
        "suggest=fold:ts-0194-fo",
    ]
    .iter()
    .map(|word| word.to_string())
    .collect();
    let command = parse_task(&words).unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());

    let exit_code = run_with(
        world.rig.daemon.paths(),
        &command,
        world.rig.repo.work(),
        &mut out,
        &mut err,
    );

    let err = String::from_utf8(err).unwrap();
    assert_eq!(exit_code, exit::OK, "{err}");
    let status = status(&world);
    let path = status
        .trim()
        .strip_prefix("?? ")
        .expect(&status)
        .to_string();
    assert!(
        world.text(&path).contains("suggest: \"fold:ts-0194-fo\"\n"),
        "{}",
        world.text(&path)
    );
}
