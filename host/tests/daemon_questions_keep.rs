//! End-to-end tests for `questions.keep` (`notes`, `items`, `local`, `none`, fallback notices, and `questions: ask`;
//! 0.7, 0.8; ts-0392-wd).
//!
//! Uses the real built-in `collide/plan` and `collide/github` packs (with `FakeApi` and fake `gh`) and minimal repo
//! packs (one with no note/comment op and no question kind, and one with `questions: ask`). Every path is under `/tmp`.

mod common;

use collide_core::change::{Actor, ActorKind};
use collide_core::events::EventBody;
use collide_core::owner::{
    BoardOpenParams, BoardOpenResult, ConfigGetParams, ConfigGetResult, QueueAnswer,
    QueueAnswerParams, QueueAnswerResult, QueueKind, QueueListParams, QueueListResult,
    RunQuestion, RunQuestionKind, RunTaskRef, TaskApplyParams, TaskApplyResult, TaskGetParams,
    TaskGetResult, TaskListParams, TaskListResult,
};
use collide_core::provider::{ApplyParams, ApplyResult};
use collide_core::state::RunState;
use collide_host::auth::ProcessTree;
use collide_host::daemon::DaemonOptions;
use collide_host::run_store::RunLaunch;
use common::clean_shell_with_path;
use common::fake_gh::{self, Gh};
use common::fake_github::{FakeApi, issue};
use common::git_repo::GitRepo;
use common::plan_rig::{EPIC, Rig, list_until, rig_with, rpc, task, trust};
use common::StopsAtThisTest;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const ORIGIN: &str = "https://github.com/acme/edge.git";
const TASK_ID: &str = "ts-0001-aa";
const TASK_KEY: &str = "plan:ts-0001-aa";
const TASK_PATH: &str = ".collide/planning/epics/ep-001-aa-alpha/tasks/ts-0001-aa-work.md";
const ISSUE_KEY: &str = "github:acme/edge#1";

/// Process tree that lets a test impersonate a run's agent when `agent` holds a run id.
struct TestTree {
    inner: StopsAtThisTest,
    agent: Arc<Mutex<Option<String>>>,
    app: Arc<std::sync::atomic::AtomicBool>,
}

impl ProcessTree for TestTree {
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
        (pid == std::process::id() && self.app.load(std::sync::atomic::Ordering::SeqCst))
            || self.inner.is_app(pid)
    }
}

fn with_fake_gh(options: &mut DaemonOptions) {
    let root = PathBuf::from(options.home.clone().expect("the fixture sets a home"));
    let dir = fake_gh::install(&root, Gh::SignedIn);
    options.shell = clean_shell_with_path(&root, &dir);
}

fn seed_run(rig: &Rig, board: &str, run: &str, task_key: &str) {
    let actor = Actor {
        kind: ActorKind::Workflow,
        run: Some(run.to_string()),
        phase: None,
    };
    rig.daemon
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
    let linked = rig
        .daemon
        .store()
        .set_run_launch(
            run,
            &RunLaunch {
                board: Some(board.to_string()),
                tasks: vec![RunTaskRef {
                    key: task_key.to_string(),
                    status: "active".to_string(),
                    title: None,
                }],
                line: "main".to_string(),
                workflow: "collide/quick".to_string(),
            },
        )
        .unwrap();
    assert!(linked);
}

fn record_question(
    rig: &Rig,
    board: &str,
    run: &str,
    task_key: &str,
    id: &str,
    kind: RunQuestionKind,
    text: &str,
    answer: Option<(&str, &str)>,
) -> i64 {
    let store = rig.daemon.store();
    let seq = store
        .record_question_asked(
            &RunQuestion {
                id: id.to_string(),
                kind,
                task: task_key.to_string(),
                run: run.to_string(),
                phase: Some("build".to_string()),
                round: Some(1),
                asked_ms: 1_000,
                text: text.to_string(),
                tokens: vec!["yes".to_string(), "no".to_string()],
                answer: None,
                answered_by: None,
                answered_ms: None,
            },
            Some(board),
        )
        .unwrap();
    if let Some((ans, by)) = answer {
        store
            .record_question_answered_seq(seq, ans, by, 2_000)
            .unwrap();
    }
    seq
}

fn task_questions(rig: &Rig, board: &str, key: &str) -> Vec<RunQuestion> {
    let got: TaskGetResult = rpc(
        rig,
        "task.get",
        &TaskGetParams {
            board: board.to_string(),
            id: key.to_string(),
            checkout: None,
        },
    )
    .unwrap();
    got.questions
}

fn queue_list(rig: &Rig, board: Option<&str>, kinds: Vec<QueueKind>) -> QueueListResult {
    rpc(
        rig,
        "queue.list",
        &QueueListParams {
            board: board.map(str::to_string),
            run: None,
            kinds,
        },
    )
    .unwrap()
}

fn config_get(rig: &Rig, board: &str, key: Option<&str>) -> ConfigGetResult {
    rpc(
        rig,
        "config.get",
        &ConfigGetParams {
            board: Some(board.to_string()),
            key: key.map(str::to_string),
            profile: None,
            with_problems: true,
        },
    )
    .unwrap()
}

fn task_list(rig: &Rig, board: &str) -> TaskListResult {
    rpc(
        rig,
        "task.list",
        &TaskListParams {
            board: board.to_string(),
            view: None,
            ready: false,
            kind: None,
            checkout: None,
            filter: None,
            limit: None,
            cursor: None,
        },
    )
    .unwrap()
}

/// Minimal provider pack with no `comment` / `addNote` op and no `question` kind.
fn plain_pack_yaml(questions_default: Option<&str>) -> String {
    let extra = questions_default
        .map(|q| format!("    questions: {q}\n"))
        .unwrap_or_default();
    format!("apiVersion: collide/v0\nname: plain\nversion: 0.1.0\nproviders:\n  plain:\n    script: provider.mjs\n{extra}")
}

const PLAIN_PROVIDER_MJS: &str = r#"import readline from 'node:readline'
const rl = readline.createInterface({ input: process.stdin })
const send = (id, result) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, result }) + '\n')
const item = {
  key: 'plain:1',
  id: '1',
  title: 'Plain task',
  state: { status: 'open', category: 'ready' },
  version: 'v1',
}
rl.on('line', (line) => {
  const msg = JSON.parse(line)
  if (msg.method === 'initialize') {
    send(msg.id, {
      scope: 'global',
      idPattern: '^[0-9]+$',
      shortIdPattern: '^[0-9]+$',
      statuses: [{ name: 'open', category: 'ready' }, { name: 'done', category: 'done' }],
      ops: [{ name: 'setStatus' }],
      capabilities: { watch: false, preview: false },
    })
  } else if (msg.method === 'list') {
    send(msg.id, { tasks: [item], collections: [], invalid: [] })
  } else if (msg.method === 'get') {
    send(msg.id, { task: msg.params.id === '1' ? item : null })
  } else if (msg.method === 'apply') {
    send(msg.id, { outcome: 'refused', message: 'unsupported' })
  } else {
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: msg.id, error: { code: -32601, message: 'unsupported' } }) + '\n')
  }
})
"#;

#[test]
fn questions_keep_notes_writes_plan_notes_and_github_comments_for_all_three_kinds() {
    let agent = Arc::new(Mutex::new(None));
    let agent_tree = agent.clone();
    let is_app = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (agent_tree, app_flag) = (agent.clone(), is_app.clone());
    let api = FakeApi::start();
    api.state().repos.insert(
        "acme/edge".to_string(),
        vec![issue("acme/edge", 1, None, "OWNER", false)],
    );
    let rig = rig_with("daemon-qkeep-notes", move |options| {
        with_fake_gh(options);
        options.process_tree = Some(Arc::new(TestTree {
            inner: StopsAtThisTest::new(),
            agent: agent_tree,
            app: app_flag,
        }));
    });
    rig.write_user(
        "config.yaml",
        &format!(
            "questions:\n  keep:\n    plan: notes\n    github: notes\nconfig:\n  collide/github:\n    apiUrl: {}\n    pollSeconds: 600\n    reconcileSeconds: 3600\n",
            api.url()
        ),
    );
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(TASK_PATH, &task(TASK_ID));
    rig.write(
        ".collide/board.yaml",
        "sources:\n  github:\n    repos: [acme/edge]\n",
    );
    rig.repo.git(&["remote", "add", "origin", ORIGIN]);
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "plan and github ready", |list| {
        list.tasks.iter().any(|t| t.key == TASK_KEY)
            && list.tasks.iter().any(|t| t.key == ISSUE_KEY)
    });

    // Config reports notes for both sources with no fallback notice.
    let cfg = config_get(&rig, &board, None);
    assert!(
        cfg.entries
            .iter()
            .any(|e| e.key == "questions.keep.plan" && e.value == Some(json!("notes")))
    );
    assert!(
        cfg.entries
            .iter()
            .any(|e| e.key == "questions.keep.github" && e.value == Some(json!("notes")))
    );
    assert!(
        !cfg.notices.iter().any(|n| n.contains("questions.keep.")),
        "unexpected notices: {:?}",
        cfg.notices
    );

    // 1. Plan source: ask_human, human_phase, unanswered question, and a real follow-up question created by the agent.
    let run_plan = "run-notes-plan";
    seed_run(&rig, &board, run_plan, TASK_KEY);
    let q1 = record_question(
        &rig,
        &board,
        run_plan,
        TASK_KEY,
        "q-ask",
        RunQuestionKind::AskHuman,
        "Use cache?",
        Some(("yes", "person")),
    );
    let q2 = record_question(
        &rig,
        &board,
        run_plan,
        TASK_KEY,
        "q-human",
        RunQuestionKind::HumanPhase,
        "Ship v1?",
        Some(("approve", "person")),
    );
    let q_un = record_question(
        &rig,
        &board,
        run_plan,
        TASK_KEY,
        "q-un",
        RunQuestionKind::AskHuman,
        "Left open?",
        None,
    );
    for seq in [q1, q2, q_un] {
        rig.daemon.export_question_seq(seq);
    }

    // Impersonate the run agent to create a follow-up question via `task.apply`.
    *agent.lock().unwrap() = Some(run_plan.to_string());
    let created: TaskApplyResult = rpc(
        &rig,
        "task.apply",
        &TaskApplyParams {
            board: board.clone(),
            source: Some("plan".to_string()),
            commit: false,
            apply: ApplyParams {
                actor: None,
                op: "create".to_string(),
                id: None,
                args: BTreeMap::from([
                    ("kind".to_string(), json!("question")),
                    ("title".to_string(), json!("Split module")),
                    ("question".to_string(), json!("Should we split this module?")),
                ]),
                version: None,
                checkout: None,
            },
        },
    )
    .unwrap();
    *agent.lock().unwrap() = None;
    let ApplyResult::Ok {
        task: qu_task, ..
    } = created.result.expect("applied")
    else {
        panic!("expected ok create");
    };
    is_app.store(true, std::sync::atomic::Ordering::SeqCst);
    let resolved: TaskApplyResult = rpc(
        &rig,
        "task.apply",
        &TaskApplyParams {
            board: board.clone(),
            source: Some("plan".to_string()),
            commit: false,
            apply: ApplyParams {
                actor: None,
                op: "resolve".to_string(),
                id: Some(qu_task.id),
                args: BTreeMap::from([("text".to_string(), json!("Split later"))]),
                version: Some(qu_task.version),
                checkout: None,
            },
        },
    )
    .unwrap();
    is_app.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(
        matches!(resolved.result, Some(ApplyResult::Ok { .. })),
        "resolved: {resolved:?}"
    );

    let task_md = std::fs::read_to_string(rig.repo.work().join(TASK_PATH)).unwrap();
    assert!(task_md.contains("## Notes"), "{task_md}");
    assert!(task_md.contains("Use cache?") && task_md.contains("yes"), "{task_md}");
    assert!(task_md.contains("Ship v1?") && task_md.contains("approve"), "{task_md}");
    assert!(task_md.contains("Left open?") && task_md.contains("unanswered"), "{task_md}");
    assert!(task_md.contains("Split module") && task_md.contains("Split later"), "{task_md}");

    // 2. GitHub source: ask_human, human_phase, and follow_up post comments on the fake GitHub issue.
    let run_gh = "run-notes-gh";
    seed_run(&rig, &board, run_gh, ISSUE_KEY);
    let g1 = record_question(
        &rig,
        &board,
        run_gh,
        ISSUE_KEY,
        "g-ask",
        RunQuestionKind::AskHuman,
        "GH ask?",
        Some(("go", "person")),
    );
    let g2 = record_question(
        &rig,
        &board,
        run_gh,
        ISSUE_KEY,
        "g-human",
        RunQuestionKind::HumanPhase,
        "GH human?",
        Some(("ok", "person")),
    );
    let g3 = record_question(
        &rig,
        &board,
        run_gh,
        ISSUE_KEY,
        "g-fu",
        RunQuestionKind::FollowUp,
        "GH follow-up?",
        Some(("done", "person")),
    );
    for seq in [g1, g2, g3] {
        rig.daemon.export_question_seq(seq);
    }
    let comments = api.state().comments.clone();
    assert_eq!(comments.len(), 3, "comments: {comments:?}");
    assert!(comments.iter().all(|(repo, num, _)| repo == "acme/edge" && *num == 1));
    assert!(comments[0].2.contains("GH ask?") && comments[0].2.contains("go"));
    assert!(comments[1].2.contains("GH human?") && comments[1].2.contains("ok"));
    assert!(comments[2].2.contains("GH follow-up?") && comments[2].2.contains("done"));
}

#[test]
fn questions_keep_items_creates_linked_qu_items_resolved_or_open_when_unanswered() {
    let rig = rig_with("daemon-qkeep-items", |_| {});
    rig.write_user("config.yaml", "questions:\n  keep:\n    plan: items\n");
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(TASK_PATH, &task(TASK_ID));
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "plan listed", |list| {
        list.tasks.iter().any(|t| t.key == TASK_KEY)
    });

    let run = "run-items-1";
    seed_run(&rig, &board, run, TASK_KEY);
    let q_ans = record_question(
        &rig,
        &board,
        run,
        TASK_KEY,
        "qi-1",
        RunQuestionKind::AskHuman,
        "Which format?",
        Some(("JSON", "person")),
    );
    let q_hum = record_question(
        &rig,
        &board,
        run,
        TASK_KEY,
        "qi-2",
        RunQuestionKind::HumanPhase,
        "Approve copy?",
        Some(("Approved", "person")),
    );
    let q_open = record_question(
        &rig,
        &board,
        run,
        TASK_KEY,
        "qi-3",
        RunQuestionKind::FollowUp,
        "Unanswered follow-up?",
        None,
    );
    for seq in [q_ans, q_hum, q_open] {
        rig.daemon.export_question_seq(seq);
    }

    let list = task_list(&rig, &board);
    let qus: Vec<_> = list
        .tasks
        .iter()
        .filter(|t| t.id.starts_with("qu-"))
        .collect();
    assert_eq!(qus.len(), 3, "expected 3 qu- items: {qus:?}");
    assert!(
        qus.iter()
            .all(|q| q.links.iter().any(|l| l.link_type == "raised-by" && l.to == TASK_ID)),
        "expected raised-by links: {qus:?}"
    );
    let resolved_count = qus.iter().filter(|q| q.state.status == "resolved").count();
    let open_count = qus.iter().filter(|q| q.state.status == "open").count();
    assert_eq!(resolved_count, 2, "qus: {qus:?}");
    assert_eq!(open_count, 1, "qus: {qus:?}");
}

#[test]
fn questions_keep_local_and_none_behavior() {
    let rig = rig_with("daemon-qkeep-local-none", |_| {});
    rig.write_user("config.yaml", "questions:\n  keep:\n    plan: local\n");
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(TASK_PATH, &task(TASK_ID));
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "plan listed", |list| {
        list.tasks.iter().any(|t| t.key == TASK_KEY)
    });

    // Local: question stays in store only, task file untouched, no qu- item created.
    let run_local = "run-local-1";
    seed_run(&rig, &board, run_local, TASK_KEY);
    let ql = record_question(
        &rig,
        &board,
        run_local,
        TASK_KEY,
        "ql-1",
        RunQuestionKind::AskHuman,
        "Stay local?",
        Some(("yes", "person")),
    );
    rig.daemon.export_question_seq(ql);
    assert_eq!(task_questions(&rig, &board, TASK_KEY).len(), 1);
    let md = std::fs::read_to_string(rig.repo.work().join(TASK_PATH)).unwrap();
    assert!(!md.contains("Stay local?"));
    assert!(!task_list(&rig, &board).tasks.iter().any(|t| t.id.starts_with("qu-")));

    // Repo overrides to none; deleting run questions clears them after run end.
    rig.write(".collide/config.yaml", "questions:\n  keep:\n    plan: none\n");
    rig.commit();
    let cfg = config_get(&rig, &board, Some("questions.keep.plan"));
    assert_eq!(cfg.entries[0].value, Some(json!("none")));
    rig.daemon.store().delete_run_questions(run_local).unwrap();
    assert!(task_questions(&rig, &board, TASK_KEY).is_empty());
}

#[test]
fn unsupported_source_falls_back_to_local_and_settings_says_so() {
    let api = FakeApi::start();
    api.state().repos.insert(
        "acme/edge".to_string(),
        vec![issue("acme/edge", 1, None, "OWNER", false)],
    );
    let rig = rig_with("daemon-qkeep-fallback", with_fake_gh);
    rig.write_user(
        "config.yaml",
        &format!(
            "questions:\n  keep:\n    github: items\n    plain: notes\nconfig:\n  collide/github:\n    apiUrl: {}\n    pollSeconds: 600\n    reconcileSeconds: 3600\n",
            api.url()
        ),
    );
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(TASK_PATH, &task(TASK_ID));
    rig.write(".collide/packs/plain/pack.yaml", &plain_pack_yaml(None));
    rig.write(".collide/packs/plain/provider.mjs", PLAIN_PROVIDER_MJS);
    rig.write(
        ".collide/board.yaml",
        "sources:\n  github:\n    repos: [acme/edge]\npacks:\n  - source: repo:.collide/packs/plain\n",
    );
    rig.repo.git(&["remote", "add", "origin", ORIGIN]);
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "github and plain ready", |list| {
        list.tasks.iter().any(|t| t.key == ISSUE_KEY)
            && list.tasks.iter().any(|t| t.key == "plain:1")
    });

    let cfg = config_get(&rig, &board, None);
    assert!(
        cfg.notices
            .iter()
            .any(|n| n.contains("questions.keep.github") && n.contains("no `question` kind")),
        "notices: {:?}",
        cfg.notices
    );
    assert!(
        cfg.notices
            .iter()
            .any(|n| n.contains("questions.keep.plain") && n.contains("no `comment` or `addNote`")),
        "notices: {:?}",
        cfg.notices
    );
}

#[test]
fn questions_ask_raises_one_queue_item_per_board_and_writes_answer_to_user_file() {
    let rig = rig_with("daemon-qkeep-ask", |_| {});
    rig.write(".collide/packs/plain/pack.yaml", &plain_pack_yaml(Some("ask")));
    rig.write(".collide/packs/plain/provider.mjs", PLAIN_PROVIDER_MJS);
    rig.write(".collide/board.yaml", "packs:\n  - source: repo:.collide/packs/plain\n");
    rig.commit();
    let board_a = rig.board();
    trust(&rig, &board_a);

    // Add a second board with the same pack declaring `questions: ask`.
    let repo_b = GitRepo::new();
    std::fs::create_dir_all(repo_b.work().join(".collide/packs/plain")).unwrap();
    std::fs::write(
        repo_b.work().join(".collide/packs/plain/pack.yaml"),
        plain_pack_yaml(Some("ask")),
    )
    .unwrap();
    std::fs::write(
        repo_b.work().join(".collide/packs/plain/provider.mjs"),
        PLAIN_PROVIDER_MJS,
    )
    .unwrap();
    std::fs::write(
        repo_b.work().join(".collide/board.yaml"),
        "packs:\n  - source: repo:.collide/packs/plain\n",
    )
    .unwrap();
    repo_b.git(&["add", "-A"]);
    repo_b.git(&["commit", "-m", "init"]);
    let opened: BoardOpenResult = rpc(
        &rig,
        "board.open",
        &BoardOpenParams {
            root: repo_b.work().display().to_string(),
            init_git: false,
        },
    )
    .unwrap();
    let board_b = opened.board.expect("board B opened").id;
    trust(&rig, &board_b);

    let items = queue_list(&rig, None, vec![QueueKind::QuestionsKeep]).items;
    assert_eq!(items.len(), 2, "expected 1 ask item per board: {items:?}");
    let item_a = items
        .iter()
        .find(|i| i.id == format!("questions-keep:{board_a}:plain"))
        .expect("board A item");
    assert_eq!(item_a.tokens, vec!["notes", "items", "local", "none"]);

    // Invalid answer refused.
    let bad = rpc::<QueueAnswerResult>(
        &rig,
        "queue.answer",
        &QueueAnswerParams {
            item: item_a.id.clone(),
            answer: QueueAnswer::Text {
                text: "invalid".to_string(),
            },
        },
    );
    assert!(bad.is_err());

    // Valid answer clears only board A, emits queue.changed, and writes to board A's user config file.
    let mut subscriber = common::subscriber::Stream::connect(rig.daemon.paths());
    subscriber.subscribe(None);
    let ok: QueueAnswerResult = rpc(
        &rig,
        "queue.answer",
        &QueueAnswerParams {
            item: item_a.id.clone(),
            answer: QueueAnswer::Text {
                text: "local".to_string(),
            },
        },
    )
    .unwrap();
    assert_eq!(ok, QueueAnswerResult::Done {});

    let mut saw_removed = None;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        match subscriber.next(std::time::Duration::from_millis(250)) {
            common::subscriber::Next::Notice(collide_core::owner::Notice::QueueChanged(changed)) => {
                if changed.removed.contains(&item_a.id) {
                    saw_removed = Some(changed);
                    break;
                }
            }
            common::subscriber::Next::Notice(_) => {}
            common::subscriber::Next::Quiet => {}
            common::subscriber::Next::Closed => panic!("subscriber closed"),
        }
    }
    let changed = saw_removed.expect("expected queue.changed removing answered questions_keep item");
    assert_eq!(changed.count, 1, "changed: {changed:?}");
    assert_eq!(changed.removed, vec![item_a.id.clone()]);

    let remaining = queue_list(&rig, None, vec![QueueKind::QuestionsKeep]).items;
    assert_eq!(remaining.len(), 1, "expected board B item to remain: {remaining:?}");
    assert_eq!(remaining[0].id, format!("questions-keep:{board_b}:plain"));

    let user_board_file = rig
        .home()
        .join(".config/collide/boards")
        .join(&board_a)
        .join("config.yaml");
    let text = std::fs::read_to_string(&user_board_file).expect("board user config written");
    assert!(
        text.contains("questions:") && (text.contains("plain: local") || text.contains("plain: \"local\"")),
        "{text}"
    );

    let cfg = config_get(&rig, &board_a, Some("questions.keep.plain"));
    assert_eq!(cfg.entries[0].value, Some(json!("local")));
}

#[test]
fn questions_keep_items_resolve_follow_up_does_not_duplicate_qu_item() {
    let agent = Arc::new(Mutex::new(None));
    let is_app = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (agent_tree, app_flag) = (agent.clone(), is_app.clone());
    let rig = rig_with("daemon-qkeep-items-resolve", move |options| {
        options.process_tree = Some(Arc::new(TestTree {
            inner: StopsAtThisTest::new(),
            agent: agent_tree,
            app: app_flag,
        }));
    });
    rig.write_user("config.yaml", "questions:\n  keep:\n    plan: items\n");
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(TASK_PATH, &task(TASK_ID));
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "plan listed", |list| {
        list.tasks.iter().any(|t| t.key == TASK_KEY)
    });

    let run = "run-items-fu-resolve";
    seed_run(&rig, &board, run, TASK_KEY);

    // Run agent creates a follow-up question item under questions.keep.plan: items.
    *agent.lock().unwrap() = Some(run.to_string());
    let created: TaskApplyResult = rpc(
        &rig,
        "task.apply",
        &TaskApplyParams {
            board: board.clone(),
            source: Some("plan".to_string()),
            commit: false,
            apply: ApplyParams {
                actor: None,
                op: "create".to_string(),
                id: None,
                args: BTreeMap::from([
                    ("kind".to_string(), json!("question")),
                    ("title".to_string(), json!("Retry policy")),
                    ("question".to_string(), json!("How many retries?")),
                ]),
                version: None,
                checkout: None,
            },
        },
    )
    .unwrap();
    *agent.lock().unwrap() = None;
    let ApplyResult::Ok {
        task: qu_task, ..
    } = created.result.expect("created")
    else {
        panic!("expected ok create");
    };

    // Person resolves the qu- item via task.apply; answer is recorded locally and no duplicate item is created.
    is_app.store(true, std::sync::atomic::Ordering::SeqCst);
    let resolved: TaskApplyResult = rpc(
        &rig,
        "task.apply",
        &TaskApplyParams {
            board: board.clone(),
            source: Some("plan".to_string()),
            commit: false,
            apply: ApplyParams {
                actor: None,
                op: "resolve".to_string(),
                id: Some(qu_task.id.clone()),
                args: BTreeMap::from([("text".to_string(), json!("Three retries"))]),
                version: Some(qu_task.version),
                checkout: None,
            },
        },
    )
    .unwrap();
    is_app.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(
        matches!(resolved.result, Some(ApplyResult::Ok { .. })),
        "resolved: {resolved:?}"
    );

    let qus: Vec<_> = task_list(&rig, &board)
        .tasks
        .into_iter()
        .filter(|t| t.id.starts_with("qu-"))
        .collect();
    assert_eq!(qus.len(), 1, "expected exactly 1 qu- item: {qus:?}");
    assert_eq!(qus[0].id, qu_task.id);
    assert_eq!(qus[0].state.status, "resolved");

    let questions = task_questions(&rig, &board, TASK_KEY);
    assert_eq!(questions.len(), 1, "questions: {questions:?}");
    assert_eq!(questions[0].answer.as_deref(), Some("Three retries"));
    assert_eq!(questions[0].answered_by.as_deref(), Some("person"));
}

#[test]
fn follow_up_uses_task_source_policy_not_planning_source() {
    let agent = Arc::new(Mutex::new(None));
    let is_app = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (agent_tree, app_flag) = (agent.clone(), is_app.clone());
    let api = FakeApi::start();
    api.state().repos.insert(
        "acme/edge".to_string(),
        vec![issue("acme/edge", 1, None, "OWNER", false)],
    );
    let rig = rig_with("daemon-qkeep-task-source", move |options| {
        with_fake_gh(options);
        options.process_tree = Some(Arc::new(TestTree {
            inner: StopsAtThisTest::new(),
            agent: agent_tree,
            app: app_flag,
        }));
    });
    rig.write_user(
        "config.yaml",
        &format!(
            "questions:\n  keep:\n    plan: items\n    github: notes\nconfig:\n  collide/github:\n    apiUrl: {}\n    pollSeconds: 600\n    reconcileSeconds: 3600\n",
            api.url()
        ),
    );
    rig.write(".collide/planning/epics/ep-001-aa-alpha/epic.md", EPIC);
    rig.write(TASK_PATH, &task(TASK_ID));
    rig.write(
        ".collide/board.yaml",
        "sources:\n  github:\n    repos: [acme/edge]\n",
    );
    rig.repo.git(&["remote", "add", "origin", ORIGIN]);
    rig.commit();
    let board = rig.board();
    trust(&rig, &board);
    list_until(&rig, &board, "plan and github ready", |list| {
        list.tasks.iter().any(|t| t.key == TASK_KEY)
            && list.tasks.iter().any(|t| t.key == ISSUE_KEY)
    });

    // A github: run files a follow-up question on the planning source.
    let run_gh = "run-gh-fu-unanswered";
    seed_run(&rig, &board, run_gh, ISSUE_KEY);
    *agent.lock().unwrap() = Some(run_gh.to_string());
    let created: TaskApplyResult = rpc(
        &rig,
        "task.apply",
        &TaskApplyParams {
            board: board.clone(),
            source: Some("plan".to_string()),
            commit: false,
            apply: ApplyParams {
                actor: None,
                op: "create".to_string(),
                id: None,
                args: BTreeMap::from([
                    ("kind".to_string(), json!("question")),
                    ("epic".to_string(), json!("ep-001-aa")),
                    ("title".to_string(), json!("Timeout unit")),
                    ("question".to_string(), json!("Seconds or milliseconds?")),
                ]),
                version: None,
                checkout: None,
            },
        },
    )
    .unwrap();
    *agent.lock().unwrap() = None;
    assert!(
        matches!(created.result, Some(ApplyResult::Ok { .. })),
        "created: {created:?}"
    );

    // Because the run's task source is github (`notes`), not plan (`items`), the row must remain unkept.
    let pending = rig.daemon.store().unkept_questions_for_run(run_gh).unwrap();
    assert_eq!(pending.len(), 1, "expected unanswered follow-up to stay unkept: {pending:?}");
    for (seq, _) in pending {
        rig.daemon.export_question_seq(seq);
    }

    let comments = api.state().comments.clone();
    assert_eq!(comments.len(), 1, "comments: {comments:?}");
    assert_eq!(comments[0].0, "acme/edge");
    assert_eq!(comments[0].1, 1);
    assert!(
        comments[0].2.contains("Timeout unit") && comments[0].2.contains("unanswered"),
        "comment: {}",
        comments[0].2
    );
}
