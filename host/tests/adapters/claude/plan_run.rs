//! A quick run on a task of the board's plan, from its start to its accept (ts-0485-sv). The provider is the real
//! built-in `collide/plan` pack from a built bundle, run by `node`: unlike the scratch source and the fake provider, it
//! refuses a status write that does not name the version of the file it changes. The other tests of quick runs use
//! scratch tasks. Every path is below the test's own root, and `claude` is fake Claude.

use super::accept::{Reviewed, adds, commit_file, reviewed_in, status};
use super::common::plan_rig::{DEADLINE, EPIC, task as task_file};
use super::common::{TempRoot, bundle, find_on_path, wait_until};
use super::file_run::{Fixture, Setup};
use super::quick_run::{answer, call, git_out, open, report_with, started, wait_ended};
use collide_core::item::Category;
use collide_core::owner::{
    BoardTrustParams, BoardTrustResult, BoardTrustReviewParams, BoardTrustReviewResult,
    QueueAnswer, QueueAnswerResult, QueueKind, QueueListParams, QueueListResult, TaskGetParams,
    TaskGetResult, TaskListParams, TaskListResult, TrustState,
};
use collide_core::provider::Task;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

const EPIC_DIR: &str = ".collide/planning/epics/ep-001-aa-alpha";
const TASK: &str = "ts-0001-aa";

fn trust(fx: &mut Fixture, board: &str) {
    let review: BoardTrustReviewResult = call(
        fx,
        "board.trust_review",
        &BoardTrustReviewParams {
            board: board.to_string(),
            line: "main".to_string(),
        },
    );
    let (TrustState::Trusted { hash } | TrustState::Untrusted { hash }) = review.trust;
    let _: BoardTrustResult = call(
        fx,
        "board.trust",
        &BoardTrustParams {
            board: board.to_string(),
            line: "main".to_string(),
            hash,
            hosts: Vec::new(),
            dev_folders: Vec::new(),
        },
    );
}

/// A run on the plan's task, at its `Review` item, and the task's file.
struct Planned {
    run: Reviewed,
    file: String,
    _root: TempRoot,
    _bundle: Box<dyn std::any::Any>,
}

fn planned() -> Planned {
    let root = TempRoot::new();
    let built = bundle("plan-run-packs");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let node = find_on_path("node", &path).expect("this test needs `node` on its PATH");
    let mut fx = Fixture::new(
        &report_with(&root, &adds("added.txt")),
        Setup {
            profile: format!("export PATH=\"$PATH:{}\"", node.parent().unwrap().display()),
            bundle: Some(built.0.clone()),
            ..Setup::default()
        },
    );
    let repo = fx.repo.clone();
    git_out(&repo, &["config", "user.name", "test"]);
    git_out(&repo, &["config", "user.email", "test@example.invalid"]);
    fs::create_dir_all(repo.join(EPIC_DIR).join("tasks")).unwrap();
    fs::write(repo.join(EPIC_DIR).join("epic.md"), EPIC).unwrap();
    let file = format!("{EPIC_DIR}/tasks/{TASK}-made-up-item.md");
    commit_file(&repo, &file, &task_file(TASK), "Add the plan");
    let board = open(&mut fx, &repo);
    trust(&mut fx, &board);

    let run: Reviewed = reviewed_in((fx, board, format!("plan:{TASK}")));

    Planned {
        run,
        file,
        _root: root,
        _bundle: Box::new(built),
    }
}

impl Planned {
    fn category(&mut self) -> Category {
        self.run.category()
    }

    fn repo(&self) -> PathBuf {
        self.run.fx.repo.clone()
    }

    /// Makes git run `script` in the checkout once accept has merged, before the task is moved.
    fn after_merge(&self, script: &str) {
        let hook = self.repo().join(".git/hooks/post-merge");
        fs::write(&hook, format!("#!/bin/sh\n{script}\n")).unwrap();
        crate::common::make_executable(&hook).unwrap();
    }

    fn accept(&mut self) {
        let answer = self.run.accept();
        assert!(
            !matches!(answer, QueueAnswerResult::Refused { .. }),
            "{answer:?}"
        );
    }

    fn assert_marked_done(&mut self) {
        let repo = self.repo();
        assert_eq!(self.category(), Category::Done);
        assert_eq!(
            git_out(&repo, &["log", "-n", "1", "--format=%s"]),
            format!("Mark plan:{TASK} done (run {})", self.run.run)
        );
        assert_eq!(
            git_out(&repo, &["show", "--name-only", "--format=", "HEAD"]),
            self.file
        );
    }
}

#[test]
fn a_plan_task_runs_to_review_and_its_accept_commits_only_what_done_wrote() {
    let mut planned = planned();
    assert_eq!(planned.category(), Category::Review);
    let repo = planned.repo();
    fs::write(repo.join(EPIC_DIR).join("notes.md"), "mine\n").unwrap();

    planned.accept();

    assert!(repo.join("added.txt").is_file(), "the work was merged");
    planned.assert_marked_done();
    assert_eq!(status(&repo), format!("?? {EPIC_DIR}/notes.md"));
}

#[test]
fn a_root_busy_after_the_merge_holds_the_done_write_and_its_commit_in_the_queue() {
    let mut planned = planned();
    let repo = planned.repo();
    fs::write(repo.join("notes.txt"), "mine\n").unwrap();
    // Not MERGE_HEAD: git removes that one itself as the merge ends.
    planned.after_merge("mkdir \"$(git rev-parse --git-path rebase-merge)\"");

    planned.accept();

    assert_eq!(planned.category(), Category::Review);
    let waiting: QueueListResult = call(
        &mut planned.run.fx,
        "queue.list",
        &QueueListParams {
            board: None,
            run: None,
            kinds: vec![],
        },
    );
    let item = waiting.items.first().expect("the write waits").clone();
    assert!(
        item.title.contains("a rebase is in progress"),
        "{}",
        item.title
    );

    fs::remove_dir(repo.join(".git/rebase-merge")).unwrap();
    answer(&mut planned.run.fx, &item, QueueAnswer::Retry {});
    wait_until("the task is committed as done", DEADLINE, || {
        git_out(&repo, &["log", "-n", "1", "--format=%s"]).starts_with("Mark ")
    });
    planned.assert_marked_done();
    assert_eq!(status(&repo), "?? notes.txt");
}

#[test]
fn a_root_off_its_ref_after_the_merge_is_not_written() {
    let mut planned = planned();
    let repo = planned.repo();
    planned.after_merge("git switch -q -c elsewhere");
    let file = repo.join(&planned.file);
    // The run's own moves (active, then review) are in the file already, not committed.
    let before = (status(&repo), fs::read_to_string(&file).unwrap());

    planned.accept();

    assert_eq!(planned.category(), Category::Review);
    assert_eq!((status(&repo), fs::read_to_string(&file).unwrap()), before);
    assert_eq!(
        git_out(&repo, &["log", "-n", "1", "--format=%s"]),
        "Add added.txt"
    );
}

#[test]
fn a_fake_run_follows_the_brief_and_on_end_keeps_its_wait() {
    let root = TempRoot::new();
    let built = bundle("task-flow-packs");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let node = find_on_path("node", &path).expect("this test needs `node` on its PATH");
    let env_dump = root.join("agent-env.json");
    let launch_dump = root.join("agent-launch.json");
    let clears = "Pick the storage backend and merge";
    let mut steps = vec![
        json!({"dump_env": env_dump.to_str().unwrap()}),
        json!({"dump_launch": launch_dump.to_str().unwrap()}),
        json!({
            "run": [
                "sh", "-c",
                "test -f \"$COLLIDE_DAEMON_ROOT/data/runs/$COLLIDE_RUN/token\""
            ]
        }),
        json!({
            "run": [
                "collide", "task", "create", "Which storage backend?",
                "kind=question",
                "question=Pick one backend for the cache.",
                "options=[\"File\",\"Memory\"]",
                "recommended=File"
            ]
        }),
        json!({
            "run": [
                "collide", "task", "create", "Tighten timeout handling",
                "goal=Seen in cache.rs:42",
                "criteria=Timeouts return an error",
                "suggest=keep"
            ]
        }),
        json!({
            "run": [
                "collide", "task", "create", "Clean up old helper",
                "goal=Seen in cache.rs:90",
                "criteria=Unused helper removed",
                "suggest=fold:ts-0001-aa"
            ]
        }),
        json!({
            "run": [
                "collide", "task", TASK, "wait",
                "waiting=person",
                format!("clears={clears}")
            ]
        }),
    ];
    steps.extend(adds("added.txt"));
    let mut fx = Fixture::new(
        &report_with(&root, &steps),
        Setup {
            profile: format!("export PATH=\"$PATH:{}\"", node.parent().unwrap().display()),
            bundle: Some(built.0.clone()),
            daemon_root_env: true,
            ..Setup::default()
        },
    );
    let repo = fx.repo.clone();
    git_out(&repo, &["config", "user.name", "test"]);
    git_out(&repo, &["config", "user.email", "test@example.invalid"]);
    fs::create_dir_all(repo.join(EPIC_DIR).join("tasks")).unwrap();
    fs::write(repo.join(EPIC_DIR).join("epic.md"), EPIC).unwrap();
    let file = format!("{EPIC_DIR}/tasks/{TASK}-made-up-item.md");
    commit_file(&repo, &file, &task_file(TASK), "Add the plan");
    let board = open(&mut fx, &repo);
    trust(&mut fx, &board);

    let key = format!("plan:{TASK}");
    wait_until("the plan source lists the task", DEADLINE, || {
        let res: TaskGetResult = call(
            &mut fx,
            "task.get",
            &TaskGetParams {
                board: board.clone(),
                id: key.clone(),
                checkout: None,
            },
        );
        res.task.is_some()
    });

    // Hide the owner's token while the run executes so `collide` cannot fall back to it if `<run_dir>/token` is absent.
    struct RestoreMode(PathBuf);
    impl Drop for RestoreMode {
        fn drop(&mut self) {
            let _ = collide_host::os::fs::set_mode(&self.0, 0o600);
        }
    }
    let token_file = fx.paths().token_file.clone();
    collide_host::os::fs::set_mode(&token_file, 0o000).unwrap();
    let _restore_token = RestoreMode(token_file);

    let run = started(&mut fx, &board, &key);
    wait_until(
        "a Review item for the run",
        Duration::from_secs(120),
        || {
            fx.queue(&run)
                .into_iter()
                .any(|item| item.kind == QueueKind::Review)
        },
    );
    let _ended = wait_ended(&mut fx, &run);
    drop(_restore_token);

    // The delivered builder brief includes the 0.10 task-flow instructions (`options`, `recommended`, `suggest`, `wait`).
    let launch: Value = serde_json::from_str(&fs::read_to_string(&launch_dump).unwrap()).unwrap();
    let argv: Vec<String> = launch["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    let agents_arg = argv
        .windows(2)
        .find(|w| w[0] == "--agents")
        .map(|w| w[1].as_str())
        .expect("launch argv did not include --agents");
    let delivered_brief = if std::path::Path::new(agents_arg).exists() {
        fs::read_to_string(agents_arg).unwrap()
    } else {
        agents_arg.to_string()
    };
    for needle in ["collide task create", "kind=question", "options=", "recommended=", "suggest=", "waiting=person"] {
        assert!(
            delivered_brief.contains(needle),
            "delivered builder brief is missing {needle:?}: {delivered_brief}"
        );
    }

    // The fake ran the real `collide` CLI with this run's identity and token, and the token is gone afterwards.
    let agent_env: Value = serde_json::from_str(&fs::read_to_string(&env_dump).unwrap()).unwrap();
    assert_eq!(agent_env["COLLIDE_RUN"], json!(run));
    assert_eq!(
        agent_env["COLLIDE_DAEMON_ROOT"],
        json!(fx.root.path().to_str().unwrap())
    );
    let run_dir = fx.paths().runs_dir.join(&run);
    assert!(
        agent_env["PATH"].as_str().unwrap().split(':').next()
            == Some(run_dir.join("bin").to_str().unwrap()),
        "PATH did not put the run's collide link first: {}",
        agent_env["PATH"]
    );
    assert!(
        !run_dir.join("token").exists(),
        "the run's token file must be removed when the run ends"
    );

    // `on_end` moved the item to `review` and kept the wait the agent wrote with the run's token.
    let got: TaskGetResult = call(
        &mut fx,
        "task.get",
        &TaskGetParams {
            board: board.clone(),
            id: key.clone(),
            checkout: None,
        },
    );
    let item = got.task.expect("the plan task is present");
    assert_eq!(item.state.category, Category::Review);
    assert_eq!(item.fields.get("waiting"), Some(&json!("person")));
    assert_eq!(item.fields.get("clears"), Some(&json!(clears)));
    assert_eq!(
        item.fields.get("waiting_by"),
        Some(&json!(format!("run {run}")))
    );
    let text = fs::read_to_string(repo.join(&file)).unwrap();
    assert!(text.contains("waiting: \"person\"\n"), "{text}");
    assert!(text.contains(&format!("clears: \"{clears}\"\n")), "{text}");
    assert!(
        text.contains(&format!("waiting_by: \"run {run}\"\n")),
        "{text}"
    );

    // The question and both follow-ups landed privately, linked `raised-by` the task, stamped with the run.
    let listed: TaskListResult = call(
        &mut fx,
        "task.list",
        &TaskListParams {
            board: board.clone(),
            view: None,
            ready: false,
            kind: None,
            checkout: None,
            filter: None,
            limit: None,
            cursor: None,
        },
    );
    let find_by_title = |title: &str| -> &Task {
        listed
            .tasks
            .iter()
            .find(|t| t.title == title)
            .unwrap_or_else(|| panic!("missing {title:?} in {:?}", listed.tasks))
    };
    let assert_agent_item = |t: &Task| {
        assert!(
            t.path.as_deref().unwrap_or("").starts_with("private:"),
            "expected private item, got {:?}",
            t.path
        );
        assert_eq!(t.fields.get("run"), Some(&json!(run)));
        assert!(
            t.links
                .iter()
                .any(|link| link.link_type == "raised-by" && link.to == TASK),
            "expected raised-by {TASK}, got {:?}",
            t.links
        );
    };

    let question = find_by_title("Which storage backend?");
    assert_agent_item(question);
    assert_eq!(question.kind.as_deref(), Some("question"));
    assert_eq!(
        question.fields.get("options"),
        Some(&json!(["File", "Memory"]))
    );
    assert_eq!(question.fields.get("recommended"), Some(&json!("File")));

    let keep = find_by_title("Tighten timeout handling");
    assert_agent_item(keep);
    assert_eq!(keep.fields.get("suggest"), Some(&json!("keep")));

    let fold = find_by_title("Clean up old helper");
    assert_agent_item(fold);
    assert_eq!(
        fold.fields.get("suggest"),
        Some(&json!(format!("fold:{TASK}")))
    );

    // None of the private items were written into the repository checkout.
    assert_eq!(
        git_out(
            &repo,
            &["ls-files", "--others", "--exclude-standard", EPIC_DIR]
        ),
        ""
    );
}
