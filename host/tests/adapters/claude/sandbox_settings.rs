//! The snapshot's sandbox settings and the launch line's permission mode (ts-0249-zx; 0.3, How a Claude run is guarded;
//! Stage 3e, "The snapshot's sandbox settings"). Over fake Claude: the files and the argv are exact; the real
//! behaviour is `ts-0243-zv`'s and `ts-0259-tq`'s. Each plan is built over a temp root (`/tmp/cdt-*`, which is reached
//! through a link on macOS) with `HOME` there too: nothing here reads the person's home.

use super::common::TempRoot;
use super::{plain_role, request, value_of};
use collide_core::adapter::{AgentAdapter, LaunchRequest, LaunchSpec};
use collide_core::guard_mode::GuardMode;
use collide_core::profile::RoleConfig;
use collide_core::sandbox_plan::SandboxPlan;
use collide_host::adapters::claude::ClaudeAdapter;
use collide_host::adapters::claude::ask::{AskProfile, ask_launch_spec};
use collide_host::adapters::claude::sandbox_settings::{
    HOME_ROWS, HOOK_TIMEOUT_S, Kind, other_sessions_glob, read_allow, read_deny_rows, read_lists,
    sandbox_settings,
};
use collide_host::adapters::claude::snapshot::snapshot_files;
use collide_host::sandbox_plan::{PlanInputs, build};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const DEFINITION: &str = "---\nname: builder\ndescription: Builds the thing\n---\nYou build.\n";

/// A tree under `root`: the person's home, a repository with a linked worktree, and the daemon's folders.
pub struct Tree {
    pub root: TempRoot,
}

impl Tree {
    pub fn new() -> Tree {
        let tree = Tree {
            root: TempRoot::new(),
        };
        for dir in [
            "home",
            "work",
            "main/.git/worktrees/work",
            "data/runs/run-1/tmp",
            "data/run",
            "data/workspaces",
        ] {
            fs::create_dir_all(tree.root.join(dir)).unwrap();
        }
        fs::write(tree.root.join("data/run/token"), "secret\n").unwrap();
        tree
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// The plan for this tree, built the way the daemon builds it, from paths that are not yet real paths.
    pub fn plan(&self, mode: GuardMode, write_paths: &[&str], hosts: &[&str]) -> SandboxPlan {
        self.plan_in(mode, write_paths, hosts, None)
    }

    /// [`Tree::plan`] for a run whose board has the toolchain cache `cache`.
    pub fn plan_in(
        &self,
        mode: GuardMode,
        write_paths: &[&str],
        hosts: &[&str],
        cache: Option<&Path>,
    ) -> SandboxPlan {
        let write_paths: Vec<String> = write_paths.iter().map(ToString::to_string).collect();
        let hosts: Vec<String> = hosts.iter().map(ToString::to_string).collect();
        build(&PlanInputs {
            mode,
            worktree: &self.path("work"),
            worktree_git_dir: &self.path("main/.git/worktrees/work"),
            run_temp: &self.path("data/runs/run-1/tmp"),
            toolchain_cache: cache,
            write_paths: &write_paths,
            hosts: &hosts,
            guard_hook: &self.path("bin/collide-guard"),
            daemon_socket: &self.path("data/run/d.sock"),
            home: &self.path("home"),
            data_dir: &self.path("data"),
            workspaces_dir: &self.path("data/workspaces"),
            run_dir: &self.path("data/runs/run-1"),
            token_file: &self.path("data/run/token"),
        })
        .expect("the plan")
    }
}

fn real(path: &Path) -> String {
    let path = collide_host::os::fs::canonicalize(path).unwrap();
    super::common::with_slashes(path.to_str().unwrap())
}

fn request_with(plan: SandboxPlan) -> LaunchRequest {
    let mut request = request(plain_role());
    request.sandbox = plan;
    request
}

fn settings_of(plan: SandboxPlan) -> Value {
    let files = snapshot_files(&request_with(plan), DEFINITION, &Map::new()).expect("a snapshot");
    serde_json::from_str(&files.settings).expect("the settings are JSON")
}

fn contained(tree: &Tree) -> Value {
    settings_of(tree.plan(GuardMode::Contained, &[], &[]))
}

fn ask_everything(tree: &Tree) -> Value {
    settings_of(tree.plan(GuardMode::AskEverything, &[], &[]))
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {value}"))
        .iter()
        .map(|item| super::common::with_slashes(item.as_str().expect("text")))
        .collect()
}

fn launch(mode: GuardMode, tree: &Tree) -> LaunchSpec {
    ClaudeAdapter
        .launch(&request_with(tree.plan(mode, &[], &[])))
        .expect("a launch line")
}

// ---- the launch line ---------------------------------------------------------------------------------------------

/// The folder that holds Claude's shared temp folder.
const CLAUDE_TMP: &str = if cfg!(target_os = "linux") {
    "/tmp"
} else {
    "/private/tmp"
};

#[test]
fn the_launch_line_carries_permission_mode_default_in_both_modes() {
    let tree = Tree::new();
    for mode in GuardMode::ALL {
        let spec = launch(mode, &tree);
        assert_eq!(
            value_of(&spec.argv, "--permission-mode"),
            Some("default"),
            "{mode:?}"
        );
        let times = spec
            .argv
            .iter()
            .filter(|word| *word == "--permission-mode")
            .count();
        assert_eq!(times, 1, "{mode:?}");
    }
}

#[test]
fn no_launch_the_adapter_builds_names_auto_or_bypass_permissions() {
    let tree = Tree::new();
    let mut lines: Vec<Vec<String>> = Vec::new();
    for mode in GuardMode::ALL {
        for role in [
            plain_role(),
            json!({ "agent": "claude" }),
            json!({ "agent": "claude", "config": "none", "compact_at": 150000 }),
        ] {
            let mut request = super::request(role);
            request.sandbox = tree.plan(mode, &[], &[]);
            lines.push(ClaudeAdapter.launch(&request).unwrap().argv);
        }
    }
    let ask = AskProfile {
        model: "haiku".into(),
        read: vec![tree.path("work")],
        config: RoleConfig::None,
        budget_usd: None,
        dir: tree.path("ask"),
    };
    lines.push(ask_launch_spec(&ask).unwrap().argv);
    for argv in lines {
        for word in &argv {
            assert!(
                ![
                    "auto",
                    "bypassPermissions",
                    "--dangerously-skip-permissions"
                ]
                .contains(&word.as_str()),
                "{word} is on the line {argv:?}"
            );
        }
    }
}

#[test]
fn the_existing_allowed_tools_rule_for_collide_is_unchanged() {
    let tree = Tree::new();
    let spec = launch(GuardMode::Contained, &tree);
    assert_eq!(
        value_of(&spec.argv, "--allowed-tools"),
        Some("Bash(collide:*)")
    );
}

// ---- the sandbox keys --------------------------------------------------------------------------------------------

#[test]
fn contained_settings_turn_the_sandbox_on_and_leave_no_way_out() {
    let sandbox = &contained(&Tree::new())["sandbox"];
    assert_eq!(sandbox["enabled"], json!(true));
    assert_eq!(sandbox["autoAllowBashIfSandboxed"], json!(true));
    assert_eq!(sandbox["allowUnsandboxedCommands"], json!(false));
    assert_eq!(sandbox["failIfUnavailable"], json!(true));
}

#[test]
fn ask_everything_keeps_the_sandbox_and_does_not_auto_allow_bash() {
    let sandbox = &ask_everything(&Tree::new())["sandbox"];
    assert_eq!(sandbox["enabled"], json!(true));
    assert_eq!(sandbox["allowUnsandboxedCommands"], json!(false));
    assert_eq!(sandbox["failIfUnavailable"], json!(true));
    // Claude's own default is true, so the key is there and says no.
    assert_eq!(sandbox["autoAllowBashIfSandboxed"], json!(false));
}

#[test]
fn excluded_commands_is_in_neither_mode() {
    let tree = Tree::new();
    for settings in [contained(&tree), ask_everything(&tree)] {
        assert!(settings["sandbox"].get("excludedCommands").is_none());
        assert!(!settings.to_string().contains("excludedCommands"));
    }
}

// ---- writes ------------------------------------------------------------------------------------------------------

#[test]
fn writes_are_allowed_in_the_worktree_the_run_temp_and_the_git_entries_a_commit_needs() {
    let tree = Tree::new();
    let work = real(&tree.path("work"));
    let git = real(&tree.path("main/.git"));
    let temp = real(&tree.path("data/runs/run-1/tmp"));
    for settings in [contained(&tree), ask_everything(&tree)] {
        assert_eq!(
            strings(&settings["sandbox"]["filesystem"]["allowWrite"]),
            [
                work.clone(),
                temp.clone(),
                format!("{git}/objects"),
                format!("{git}/refs"),
                format!("{git}/logs"),
                format!("{git}/worktrees/work"),
                format!("{git}/packed-refs"),
                format!("{git}/packed-refs.lock"),
            ]
        );
    }
}

#[test]
fn the_git_config_and_hooks_of_the_main_checkout_are_not_writable() {
    let tree = Tree::new();
    let git = real(&tree.path("main/.git"));
    let allowed = strings(&contained(&tree)["sandbox"]["filesystem"]["allowWrite"]);
    for name in ["config", "hooks", "info", "config.worktree"] {
        assert!(
            !allowed.iter().any(|path| path == &format!("{git}/{name}")),
            "{name}"
        );
    }
    assert!(!allowed.contains(&git), "the whole .git is not writable");
}

#[test]
fn writes_are_denied_to_the_worktrees_git_file_and_three_files_of_its_git_folder() {
    let tree = Tree::new();
    let work = real(&tree.path("work"));
    let git = real(&tree.path("main/.git"));
    for settings in [contained(&tree), ask_everything(&tree)] {
        let denied = strings(&settings["sandbox"]["filesystem"]["denyWrite"]);
        for path in [
            format!("{work}/.git"),
            format!("{git}/worktrees/work/commondir"),
            format!("{git}/worktrees/work/gitdir"),
            format!("{git}/worktrees/work/config.worktree"),
        ] {
            assert!(denied.contains(&path), "{path} in {denied:?}");
        }
    }
}

#[test]
fn the_other_claude_sessions_temp_folders_are_denied_for_reads_and_writes_and_the_folder_itself_is_not()
 {
    let tree = Tree::new();
    let plan = tree.plan(GuardMode::Contained, &[], &[]);
    let glob = format!("{CLAUDE_TMP}/claude-{}/-**", plan.uid);
    assert_eq!(other_sessions_glob(plan.uid), glob);
    let settings = settings_of(plan.clone());
    let filesystem = &settings["sandbox"]["filesystem"];
    assert!(strings(&filesystem["denyWrite"]).contains(&glob));
    assert!(strings(&filesystem["denyRead"]).contains(&glob));
    let whole = format!("{CLAUDE_TMP}/claude-{}", plan.uid);
    for list in ["denyWrite", "denyRead", "allowWrite"] {
        let held = strings(&filesystem[list]);
        assert!(
            !held
                .iter()
                .any(|path| path == &whole || path == &format!("{whole}/**")),
            "{list} must not name the whole folder: it broke every Bash call (measured)"
        );
    }
}

// ---- permissions ------------------------------------------------------------------------------------------------

#[test]
fn contained_allows_bash_and_edit_and_write_in_the_worktree() {
    let tree = Tree::new();
    let work = super::common::in_a_rule(&real(&tree.path("work")));
    let allow = strings(&contained(&tree)["permissions"]["allow"]);
    assert_eq!(
        allow,
        [
            "Bash".to_string(),
            format!("Edit(/{work}/**)"),
            format!("Write(/{work}/**)")
        ]
    );
}

#[test]
fn ask_everything_allows_neither_bash_nor_edit_nor_write() {
    let permissions = &ask_everything(&Tree::new())["permissions"];
    assert!(permissions.get("allow").is_none(), "{permissions}");
    let rules = strings(&permissions["deny"]);
    for rule in rules {
        assert!(!rule.starts_with("Bash"), "{rule}");
    }
}

#[test]
fn both_modes_deny_edit_and_write_on_the_worktrees_git_file() {
    let tree = Tree::new();
    let work = super::common::in_a_rule(&real(&tree.path("work")));
    for settings in [contained(&tree), ask_everything(&tree)] {
        let deny = strings(&settings["permissions"]["deny"]);
        assert!(deny.contains(&format!("Edit(/{work}/.git)")), "{deny:?}");
        assert!(deny.contains(&format!("Write(/{work}/.git)")), "{deny:?}");
    }
}

// ---- the hook ---------------------------------------------------------------------------------------------------

/// The command of a hook as a path with `/`: a path of Windows is quoted, for the shell that runs it.
fn unquoted(command: &Value) -> String {
    super::common::with_slashes(command.as_str().unwrap().trim_matches('\''))
}

#[test]
fn both_modes_run_the_guard_on_bash_calls_and_block_when_it_fails() {
    let tree = Tree::new();
    let guard = real(tree.root.path()) + "/bin/collide-guard";
    for settings in [contained(&tree), ask_everything(&tree)] {
        let entries = settings["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["matcher"], "Bash");
        let hooks = entries[0]["hooks"].as_array().unwrap();
        assert_eq!(hooks.len(), 1);
        assert_eq!(hooks[0]["type"], "command");
        assert_eq!(unquoted(&hooks[0]["command"]), guard);
        assert_eq!(hooks[0]["onFailure"], "block");
        assert!(hooks[0]["timeout"].as_u64().unwrap() >= 10);
        assert_eq!(hooks[0]["timeout"], json!(HOOK_TIMEOUT_S));
    }
}

#[test]
fn a_hook_path_with_a_space_or_a_quote_is_one_shell_word() {
    let tree = Tree::new();
    let mut plan = tree.plan(GuardMode::Contained, &[], &[]);
    plan.guard_hook = PathBuf::from("/opt/it's here/collide-guard");
    let settings = settings_of(plan);
    assert_eq!(
        settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
        json!("'/opt/it'\\''s here/collide-guard'")
    );
}

#[test]
fn the_canary_session_start_hook_stays_beside_the_guard() {
    let settings = contained(&Tree::new());
    let command = settings["hooks"]["SessionStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(command.starts_with("echo "), "{command}");
    assert_eq!(settings["autoMemoryEnabled"], json!(false));
}

// ---- the network and the sockets ---------------------------------------------------------------------------------

#[test]
fn the_network_list_holds_the_plans_hosts_and_nothing_else() {
    let tree = Tree::new();
    let none = &contained(&tree)["sandbox"]["network"];
    assert_eq!(none["allowedDomains"], json!([]));
    let settings = settings_of(tree.plan(
        GuardMode::Contained,
        &[],
        &["crates.io", "registry.npmjs.org"],
    ));
    assert_eq!(
        settings["sandbox"]["network"]["allowedDomains"],
        json!(["crates.io", "registry.npmjs.org"])
    );
}

#[test]
fn loopback_may_be_bound_and_the_sockets_are_the_daemons_and_the_run_temps() {
    let tree = Tree::new();
    let socket = real(&tree.path("data/run")) + "/d.sock";
    let temp = real(&tree.path("data/runs/run-1/tmp"));
    for settings in [contained(&tree), ask_everything(&tree)] {
        let network = &settings["sandbox"]["network"];
        assert_eq!(network["allowLocalBinding"], json!(true));
        assert_eq!(
            strings(&network["allowUnixSockets"]),
            [socket.clone(), temp.clone()]
        );
    }
}

// ---- the board's extra write paths ------------------------------------------------------------------------------

#[test]
fn an_extra_write_path_reached_through_a_link_is_written_resolved() {
    let tree = Tree::new();
    let plan = tree.plan(GuardMode::Contained, &["/tmp/cdt-**"], &[]);
    assert_eq!(
        strings(&json!(plan.write_paths)),
        [format!("{}/cdt-**", real(Path::new("/tmp")))]
    );
    #[cfg(target_os = "macos")]
    assert_eq!(plan.write_paths, ["/private/tmp/cdt-**"]);
    let allowed = strings(&settings_of(plan)["sandbox"]["filesystem"]["allowWrite"]);
    assert!(
        allowed.contains(&format!("{}/cdt-**", real(Path::new("/tmp")))),
        "{allowed:?}"
    );
    // `/tmp` is a link on macOS only.
    #[cfg(target_os = "macos")]
    assert!(!allowed.iter().any(|path| path == "/tmp/cdt-**"));
}

#[test]
fn an_extra_write_path_through_a_linked_folder_of_the_temp_root_is_resolved_too() {
    let tree = Tree::new();
    collide_host::os::fs::symlink(tree.path("data"), tree.path("via-link")).unwrap();
    let entry = format!("{}/via-link/cache-**", tree.root.path().display());
    let plan = tree.plan(GuardMode::Contained, &[&entry], &[]);
    assert_eq!(
        plan.write_paths
            .iter()
            .map(|path| super::common::with_slashes(path))
            .collect::<Vec<_>>(),
        [format!("{}/cache-**", real(&tree.path("data")))]
    );
}

#[test]
fn the_toolchain_cache_and_pnpms_lock_folders_are_written_before_the_extra_paths_and_the_cache_is_read_again()
 {
    let tree = Tree::new();
    let cache = tree.path("data/toolchains/board-a");
    let plan = tree.plan_in(GuardMode::Contained, &["/tmp/cdt-**"], &[], Some(&cache));
    let settings = settings_of(plan);
    let written = strings(&settings["sandbox"]["filesystem"]["allowWrite"]);
    let tmp = real(Path::new("/tmp"));
    let uid = collide_host::sysproc::daemon_uid();
    let n = written.len();
    assert_eq!(
        written[n - 4..],
        [
            real(&tree.path("data")) + "/toolchains/board-a",
            format!("{tmp}/pnpm-store-operation-locks-{uid}"),
            format!("{tmp}/pnpm-dir-locks-{uid}"),
            format!("{tmp}/cdt-**"),
        ]
    );
    let read_again = strings(&settings["sandbox"]["filesystem"]["allowRead"]);
    assert!(read_again.contains(&(real(&tree.path("data")) + "/toolchains/board-a")));
    let none = settings_of(tree.plan(GuardMode::Contained, &[], &[]));
    let written = strings(&none["sandbox"]["filesystem"]["allowWrite"]);
    assert!(
        !written
            .iter()
            .any(|path| path.contains("toolchains") || path.contains("pnpm-"))
    );
}

#[test]
fn an_extra_write_path_is_never_a_unix_socket_entry() {
    let tree = Tree::new();
    let settings =
        settings_of(tree.plan(GuardMode::Contained, &["/tmp/cdt-**", "/tmp/lk-**"], &[]));
    let sockets = strings(&settings["sandbox"]["network"]["allowUnixSockets"]);
    assert_eq!(sockets.len(), 2, "{sockets:?}");
    assert!(!sockets.iter().any(|path| path.contains('*')));
    assert!(
        !sockets
            .iter()
            .any(|path| path == "/private/tmp" || path == "/tmp")
    );
}

#[test]
fn the_extra_write_paths_come_after_the_fixed_ones_in_allow_write() {
    let tree = Tree::new();
    let settings =
        settings_of(tree.plan(GuardMode::Contained, &["/tmp/cdt-**", "/tmp/lk-**"], &[]));
    let allowed = strings(&settings["sandbox"]["filesystem"]["allowWrite"]);
    let tail: Vec<&String> = allowed.iter().rev().take(2).collect();
    assert!(
        tail[0].ends_with("/lk-**") && tail[1].ends_with("/cdt-**"),
        "{allowed:?}"
    );
}

// ---- the read-deny list ------------------------------------------------------------------------------------------

/// The person's home with every row's path made, except that `.aws` is a link to a folder elsewhere.
fn home_with_a_linked_row(tree: &Tree) {
    let elsewhere = tree.path("dotfiles/aws");
    fs::create_dir_all(&elsewhere).unwrap();
    collide_host::os::fs::symlink(&elsewhere, tree.path("home/.aws")).unwrap();
}

#[test]
fn every_home_row_is_denied_for_reads_as_a_real_path_with_its_rule() {
    let tree = Tree::new();
    home_with_a_linked_row(&tree);
    let settings = contained(&tree);
    let denied = strings(&settings["sandbox"]["filesystem"]["denyRead"]);
    let rules = strings(&settings["permissions"]["deny"]);
    let home = real(&tree.path("home"));
    for row in HOME_ROWS {
        let expected = if row.path == ".aws" {
            real(&tree.path("dotfiles/aws"))
        } else {
            format!("{home}/{}", row.path)
        };
        assert!(
            denied.contains(&expected),
            "{} -> {expected} in {denied:?}",
            row.path
        );
        let expected = super::common::in_a_rule(&expected);
        let rule = match row.kind {
            Kind::Folder => format!("Read(/{expected}/**)"),
            Kind::File => format!("Read(/{expected})"),
        };
        // The transcripts folder holds the run's own, which is read again, so only the sandbox's list names it.
        assert_eq!(
            rules.contains(&rule),
            row.path != ".claude/projects",
            "{rule}"
        );
    }
}

#[test]
fn the_rows_name_what_the_person_asked_for_and_leave_gitconfig_out() {
    let wanted = [
        ".ssh",
        ".aws",
        ".config/gh",
        ".config/gcloud",
        ".netrc",
        ".git-credentials",
        ".npmrc",
        ".cargo/credentials.toml",
        ".docker",
        ".kube",
        ".gnupg",
        ".codex/auth.json",
        ".local/share/opencode/auth.json",
        ".pi/agent/auth.json",
        ".config/goose/secrets.yaml",
        ".claude.json",
        ".claude/projects",
        ".config/collide",
        "Library/Application Support/Google/Chrome",
    ];
    let rows: Vec<&str> = HOME_ROWS.iter().map(|row| row.path).collect();
    for path in wanted {
        assert!(rows.contains(&path), "{path}");
    }
    assert!(!rows.iter().any(|path| path.contains("gitconfig")));
}

#[test]
fn every_row_has_a_reason() {
    for row in HOME_ROWS {
        assert!(row.reason.len() >= 8, "{}", row.path);
    }
}

#[test]
fn every_read_deny_row_is_absolute_and_has_no_tilde() {
    let tree = Tree::new();
    let plan = tree.plan(GuardMode::Contained, &[], &[]);
    for row in HOME_ROWS {
        assert!(
            !row.path.starts_with('/') && !row.path.contains('~'),
            "{}",
            row.path
        );
    }
    let rows = read_deny_rows(&plan).unwrap();
    assert!(rows.len() > HOME_ROWS.len());
    for row in &rows {
        let text = row.path.to_str().unwrap();
        assert!(row.path.is_absolute(), "{text}");
        assert!(!text.contains('~'), "{text}");
        assert!(!row.reason.is_empty());
    }
    let settings = settings_of(plan);
    for path in strings(&settings["sandbox"]["filesystem"]["denyRead"]) {
        assert!(
            collide_host::os::fs::is_rooted(&path) && !path.contains('~'),
            "{path}"
        );
    }
}

#[test]
fn the_read_lists_of_the_settings_are_the_rows_the_kept_paths_and_the_other_sessions_folder() {
    let tree = Tree::new();
    let plan = tree.plan(GuardMode::Contained, &[], &[]);
    let rows: Vec<PathBuf> = read_deny_rows(&plan)
        .unwrap()
        .into_iter()
        .map(|row| row.path)
        .collect();
    let kept = read_allow(&plan).unwrap();
    let settings = Value::Object(sandbox_settings(&plan).unwrap());
    let lists = read_lists(&settings).expect("the settings have a list");
    assert_eq!(
        lists.deny, rows,
        "the glob of the other sessions' folders is not a row"
    );
    assert_eq!(lists.keep, kept);
    assert_eq!(
        lists.sessions,
        [PathBuf::from(format!("{CLAUDE_TMP}/claude-{}", plan.uid))],
        "the guard is given the folder that holds the sessions' folders, from the snapshot's glob"
    );
}

#[test]
fn only_a_glob_of_the_shape_folder_slash_dash_stars_is_a_sessions_folder() {
    let settings = json!({"sandbox": {"filesystem": {"denyRead": [
        "/a/-**", "/b/**", "/c/-*/x", "-**", "/d/e"
    ], "allowRead": []}}});
    let lists = read_lists(&settings).expect("a list");
    assert_eq!(lists.sessions, [PathBuf::from("/a")]);
    assert_eq!(lists.deny, [PathBuf::from("/d/e")]);
}

#[test]
fn the_runs_own_temp_folder_in_claudes_is_read_again_by_the_transcript_folders_name() {
    let tree = Tree::new();
    let plan = tree.plan(GuardMode::Contained, &[], &[]);
    let worktree = real(&tree.path("work"));
    let encoded: String = worktree
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    // The folder is not there (Claude makes it at session start), and the path is still the real `/private/tmp` one.
    let own = format!("{CLAUDE_TMP}/claude-{}/{encoded}", plan.uid);
    // `/private` is on the current drive on Windows, where Claude has no sandbox that reads the list.
    let own = if cfg!(windows) {
        format!("C:{own}")
    } else {
        own
    };
    assert!(read_allow(&plan).unwrap().contains(&PathBuf::from(&own)));
    let settings = settings_of(plan);
    let filesystem = &settings["sandbox"]["filesystem"];
    assert!(strings(&filesystem["allowRead"]).contains(&own));
    let glob = strings(&filesystem["denyRead"]);
    assert!(glob.iter().any(|path| path.ends_with("/-**")), "{glob:?}");
}

#[test]
fn settings_with_no_sandbox_have_no_read_lists() {
    assert_eq!(read_lists(&json!({"permissions": {"deny": []}})), None);
}

#[test]
fn collides_data_folder_and_the_cli_token_are_denied_and_the_runs_own_folder_is_read_again() {
    let tree = Tree::new();
    let settings = contained(&tree);
    let filesystem = &settings["sandbox"]["filesystem"];
    let denied = strings(&filesystem["denyRead"]);
    let data = real(&tree.path("data"));
    assert!(denied.contains(&data));
    assert!(denied.contains(&format!("{data}/run/token")));
    let again = strings(&filesystem["allowRead"]);
    for path in [
        real(&tree.path("work")),
        real(&tree.path("data/runs/run-1")),
        format!("{data}/run/d.sock"),
    ] {
        assert!(again.contains(&path), "{path} in {again:?}");
    }
    // The token is not re-allowed by the run's own folder or the socket.
    assert!(
        !again
            .iter()
            .any(|path| path == &format!("{data}/run") || path == &data)
    );
}

#[test]
fn a_workspaces_folder_outside_the_data_folder_is_denied_for_reads_on_its_own() {
    let tree = Tree::new();
    fs::create_dir_all(tree.path("elsewhere/workspaces")).unwrap();
    let mut plan = tree.plan(GuardMode::Contained, &[], &[]);
    plan.workspaces_dir =
        collide_host::os::fs::canonicalize(tree.path("elsewhere/workspaces")).unwrap();
    let denied = strings(&settings_of(plan.clone())["sandbox"]["filesystem"]["denyRead"]);
    assert!(denied.contains(&real(&tree.path("elsewhere/workspaces"))));
    let inside = tree.plan(GuardMode::Contained, &[], &[]);
    let denied = strings(&settings_of(inside)["sandbox"]["filesystem"]["denyRead"]);
    assert!(
        !denied.contains(&real(&tree.path("data/workspaces"))),
        "inside the data folder already"
    );
}

#[test]
fn the_rule_for_the_data_folder_is_left_to_the_sandbox_because_the_run_keeps_reading_in_it() {
    let tree = Tree::new();
    let data = super::common::in_a_rule(&real(&tree.path("data")));
    let rules = strings(&contained(&tree)["permissions"]["deny"]);
    assert!(!rules.contains(&format!("Read(/{data}/**)")));
    assert!(rules.contains(&format!("Read(/{data}/run/token)")));
}

// ---- the files -------------------------------------------------------------------------------------------------

#[test]
fn two_calls_with_the_same_plan_give_the_same_settings() {
    let tree = Tree::new();
    let first = snapshot_files(
        &request_with(tree.plan(GuardMode::Contained, &["/tmp/cdt-**"], &["crates.io"])),
        DEFINITION,
        &Map::new(),
    )
    .unwrap();
    let second = snapshot_files(
        &request_with(tree.plan(GuardMode::Contained, &["/tmp/cdt-**"], &["crates.io"])),
        DEFINITION,
        &Map::new(),
    )
    .unwrap();
    assert_eq!(first, second);
}

#[cfg(unix)]
#[test]
fn a_path_that_is_not_utf8_is_refused_naming_it() {
    use std::os::unix::ffi::OsStringExt;
    let tree = Tree::new();
    let mut plan = tree.plan(GuardMode::Contained, &[], &[]);
    plan.worktree = PathBuf::from(std::ffi::OsString::from_vec(b"/work/\xff".to_vec()));
    let error = snapshot_files(&request_with(plan), DEFINITION, &Map::new()).unwrap_err();
    assert!(error.to_string().contains("not valid UTF-8"), "{error}");
}

// ---- through the daemon: the snapshot and the line of a prompt run ----------------------------------------------

use super::file_run::Fixture;
use super::quick_run::{quick, record_of, start, start_params, wait_item};
use collide_core::owner::{QueueKind, RunStartResult};

/// Starts the board's one task in `mode`, waits for review, and returns the run's snapshot settings and the fake's
/// last call.
fn prompt_run_in(fx: &mut Fixture, board: &str, key: &str, mode: GuardMode) -> (Value, String) {
    let mut params = start_params(board, &[key], None);
    params.guard_mode = Some(mode);
    let RunStartResult::Started { run } = start(fx, &params) else {
        panic!("the start is refused");
    };
    wait_item(fx, &run, QueueKind::Review);
    let record = record_of(fx, &run);
    assert_eq!(record.guard_mode, Some(mode));
    let path = fx
        .paths()
        .runs_dir
        .join(&run)
        .join("snapshot/settings.json");
    let settings =
        serde_json::from_str(&fs::read_to_string(&path).expect("the snapshot's settings"))
            .expect("the settings are JSON");
    let call = fx.claude.calls().pop().expect("a call of fake Claude");
    (settings, call)
}

#[test]
fn a_prompt_run_in_each_mode_writes_the_matching_snapshot_and_passes_permission_mode_default() {
    for mode in GuardMode::ALL {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[]);
        let (settings, call) = prompt_run_in(&mut fx, &board, &key, mode);
        assert!(
            call.contains("--permission-mode default"),
            "{mode:?}: {call}"
        );
        assert!(!call.contains("bypassPermissions"), "{call}");
        assert_eq!(
            settings["sandbox"]["autoAllowBashIfSandboxed"],
            json!(mode == GuardMode::Contained),
            "{mode:?}"
        );
        assert_eq!(
            settings["permissions"].get("allow").is_some(),
            mode == GuardMode::Contained,
            "{mode:?}"
        );
        assert_eq!(
            settings["hooks"]["PreToolUse"][0]["hooks"][0]["onFailure"],
            "block"
        );
    }
}

#[test]
fn the_snapshot_of_a_run_names_the_runs_real_worktree_temp_folder_and_the_guard_beside_the_daemon()
{
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let (settings, _) = prompt_run_in(&mut fx, &board, &key, GuardMode::Contained);
    let guard = real(fx.root.path()) + "/bin/collide-guard";
    assert_eq!(
        unquoted(&settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"]),
        guard
    );
    let allowed = strings(&settings["sandbox"]["filesystem"]["allowWrite"]);
    let temps: Vec<&String> = allowed
        .iter()
        .filter(|path| path.ends_with("/tmp"))
        .collect();
    assert_eq!(temps.len(), 1, "{allowed:?}");
    assert!(temps[0].starts_with(&real(fx.root.path())), "{temps:?}");
    assert!(
        Path::new(temps[0]).is_dir(),
        "the run's temp folder is made"
    );
    let sockets = strings(&settings["sandbox"]["network"]["allowUnixSockets"]);
    assert_eq!(sockets[1], *temps[0]);
    assert!(sockets[0].ends_with(".sock"), "{sockets:?}");
}

#[test]
fn an_extra_write_path_in_the_users_board_file_reaches_the_run_snapshot() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    let dir = fx.root.join("home/.config/collide/boards").join(&board);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("config.yaml"),
        "run:\n  write_paths: [/tmp/cdt-**]\n",
    )
    .unwrap();
    let (settings, _) = prompt_run_in(&mut fx, &board, &key, GuardMode::Contained);
    let allowed = strings(&settings["sandbox"]["filesystem"]["allowWrite"]);
    assert!(
        allowed.contains(&format!("{}/cdt-**", real(Path::new("/tmp")))),
        "{allowed:?}"
    );
    let sockets = strings(&settings["sandbox"]["network"]["allowUnixSockets"]);
    assert!(
        !sockets.iter().any(|path| path.contains('*')),
        "{sockets:?}"
    );
}

#[test]
fn a_bad_write_path_in_the_users_file_refuses_the_run_naming_the_key() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    fs::create_dir_all(fx.root.join("home/.config/collide")).unwrap();
    fs::write(
        fx.root.join("home/.config/collide/config.yaml"),
        "run:\n  write_paths: ['/tmp/cdt-*']\n",
    )
    .unwrap();
    let result = start(&mut fx, &start_params(&board, &[&key], None));
    let text = format!("{result:?}");
    assert!(text.contains("run.write_paths"), "{text}");
    assert!(text.contains("/tmp/cdt-*"), "{text}");
}

// ---- the rules in the prompt and the blanked env (ts-0256-jw) -----------------------------------------------------

use collide_core::rules_block::RULES_BLOCK_HEADER;

const GUARD_FIXTURE: &str = include_str!("fixtures/user-settings-guard.json");

/// The backticked spans of the line of `block` that starts with `label`, sorted.
fn block_spans(block: &str, label: &str) -> Vec<String> {
    let line = block
        .lines()
        .find(|line| line.starts_with(label))
        .unwrap_or_else(|| panic!("no `{label}` line in\n{block}"));
    let mut spans: Vec<String> = line
        .split('`')
        .skip(1)
        .step_by(2)
        .map(super::common::with_slashes)
        .collect();
    spans.sort();
    spans
}

fn sorted(mut items: Vec<String>) -> Vec<String> {
    items.sort();
    items
}

/// The rules block at the end of an agents file's prompt.
fn block_in(agents: &Value) -> String {
    let prompt = agents["collide-demo-builder"]["prompt"]
        .as_str()
        .or_else(|| {
            agents
                .as_object()
                .and_then(|all| all.values().next())
                .and_then(|agent| agent["prompt"].as_str())
        })
        .expect("a prompt");
    let start = prompt.find(RULES_BLOCK_HEADER).expect("the rules block");
    prompt[start..].to_string()
}

#[test]
fn every_path_in_allow_write_and_every_host_in_allowed_domains_is_in_the_block_and_nothing_else_is()
{
    for mode in GuardMode::ALL {
        let tree = Tree::new();
        let cache = tree.path("data/toolchains/board-a");
        let plan = tree.plan_in(
            mode,
            &["/tmp/cdt-**"],
            &["crates.io", "registry.npmjs.org"],
            Some(&cache),
        );
        let files = snapshot_files(&request_with(plan), DEFINITION, &Map::new()).unwrap();
        let settings: Value = serde_json::from_str(&files.settings).unwrap();
        let agents: Value = serde_json::from_str(&files.agents).unwrap();
        let block = block_in(&agents);
        assert_eq!(
            block_spans(&block, "- Writable:"),
            sorted(strings(&settings["sandbox"]["filesystem"]["allowWrite"])),
            "{mode:?}: the writable line and allowWrite differ"
        );
        assert_eq!(
            block_spans(&block, "- Hosts:"),
            sorted(strings(&settings["sandbox"]["network"]["allowedDomains"])),
            "{mode:?}: the hosts line and allowedDomains differ"
        );
        let paths_anywhere: Vec<String> = block
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|span| collide_host::os::fs::is_rooted(span))
            .map(super::common::with_slashes)
            .collect();
        assert_eq!(
            sorted(paths_anywhere),
            block_spans(&block, "- Writable:"),
            "{mode:?}: a path outside the writable line"
        );
    }
}

fn snapshot_file(fx: &Fixture, run: &str, name: &str) -> Value {
    let path = fx.paths().runs_dir.join(run).join("snapshot").join(name);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The `env` of the snapshot's settings without the scrub switch that every run on Linux has
/// ([`collide_host::adapters::claude::launch::RUN_SUBPROCESS_SCRUB`]). `Null` where nothing else is set.
fn snapshot_env(fx: &Fixture, run: &str) -> Value {
    let mut env = snapshot_file(fx, run, "settings.json")["env"].clone();
    if cfg!(target_os = "linux") {
        let names = env.as_object_mut().expect("Linux always sets the scrub");
        assert_eq!(
            names.remove("CLAUDE_CODE_SUBPROCESS_ENV_SCRUB"),
            Some(json!("0"))
        );
        if names.is_empty() {
            return Value::Null;
        }
    }
    env
}

fn write_user_settings(fx: &Fixture, text: &str) -> PathBuf {
    let path = fx.root.join("home/.claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, text).unwrap();
    path
}

/// Starts the board's one task in `mode` and returns the run once it reaches review.
fn run_in(fx: &mut Fixture, board: &str, key: &str, mode: GuardMode) -> String {
    let mut params = start_params(board, &[key], None);
    params.guard_mode = Some(mode);
    let RunStartResult::Started { run } = start(fx, &params) else {
        panic!("the start is refused");
    };
    wait_item(fx, &run, QueueKind::Review);
    run
}

#[test]
fn a_secret_shaped_env_name_in_the_users_settings_is_blank_in_the_snapshot_and_named_on_the_run_in_both_modes()
 {
    for mode in GuardMode::ALL {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[]);
        let path = write_user_settings(&fx, GUARD_FIXTURE);
        let run = run_in(&mut fx, &board, &key, mode);
        assert_eq!(
            snapshot_env(&fx, &run),
            json!({ "MY_API_KEY": "" }),
            "{mode:?}"
        );
        let record = record_of(&mut fx, &run);
        assert_eq!(record.env_blanked, ["MY_API_KEY"], "{mode:?}");
        let wire = serde_json::to_string(&record).unwrap();
        assert!(!wire.contains("FIXTURE-SECRET-VALUE"), "{wire}");
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            GUARD_FIXTURE,
            "the person's own file is read, never written"
        );
    }
}

#[test]
fn a_run_whose_users_settings_have_no_secret_env_name_writes_no_env_and_names_none() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_user_settings(&fx, r#"{ "env": { "EDITOR": "vi" } }"#);
    let run = run_in(&mut fx, &board, &key, GuardMode::Contained);
    assert!(snapshot_env(&fx, &run).is_null());
    assert!(record_of(&mut fx, &run).env_blanked.is_empty());
}

#[test]
fn a_users_settings_file_that_cannot_be_read_leaves_the_blanking_out_and_the_run_still_starts() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_user_settings(&fx, "{ \"env\": ");
    let run = run_in(&mut fx, &board, &key, GuardMode::Contained);
    assert!(snapshot_env(&fx, &run).is_null());
    assert!(record_of(&mut fx, &run).env_blanked.is_empty());
}

#[test]
fn the_agents_prompt_of_a_run_ends_with_the_block_and_the_block_matches_the_runs_settings() {
    for mode in GuardMode::ALL {
        let root = TempRoot::new();
        let (mut fx, board, key) = quick(&root, &[]);
        let run = run_in(&mut fx, &board, &key, mode);
        let agents = snapshot_file(&fx, &run, "agents.json");
        let prompt = agents
            .as_object()
            .and_then(|all| all.values().next())
            .and_then(|agent| agent["prompt"].as_str())
            .expect("a prompt")
            .to_string();
        let block = block_in(&agents);
        assert!(prompt.ends_with(&block), "{mode:?}");
        assert!(
            prompt.len() > block.len(),
            "the role's own prompt comes first"
        );
        let settings = snapshot_file(&fx, &run, "settings.json");
        assert_eq!(
            block_spans(&block, "- Writable:"),
            sorted(strings(&settings["sandbox"]["filesystem"]["allowWrite"])),
            "{mode:?}"
        );
        assert_eq!(
            block_spans(&block, "- Hosts:"),
            sorted(strings(&settings["sandbox"]["network"]["allowedDomains"])),
            "{mode:?}"
        );
        assert!(
            block.contains(if mode == GuardMode::AskEverything {
                "each command asks the person"
            } else {
                "run without asking"
            }),
            "{mode:?}: {block}"
        );
    }
}

#[test]
fn a_wrong_shape_elsewhere_in_the_users_settings_does_not_stop_the_blanking() {
    // Claude may still load the file's `env`, so a secret-shaped name must be blank whatever else is wrong.
    for (what, text) in [
        (
            "permissions.allow not a list",
            r#"{ "permissions": { "allow": "Bash" }, "env": { "MY_API_KEY": "x", "EDITOR": "vi" } }"#,
        ),
        (
            "permissions.defaultMode not text",
            r#"{ "permissions": { "defaultMode": 3 }, "env": { "MY_API_KEY": "x" } }"#,
        ),
        (
            "a hook event that is not a list",
            r#"{ "hooks": { "PreToolUse": "oops" }, "env": { "MY_API_KEY": "x" } }"#,
        ),
    ] {
        for mode in GuardMode::ALL {
            let root = TempRoot::new();
            let (mut fx, board, key) = quick(&root, &[]);
            write_user_settings(&fx, text);
            let run = run_in(&mut fx, &board, &key, mode);
            assert_eq!(
                snapshot_env(&fx, &run),
                json!({ "MY_API_KEY": "" }),
                "{what}, {mode:?}"
            );
            assert_eq!(
                record_of(&mut fx, &run).env_blanked,
                ["MY_API_KEY"],
                "{what}, {mode:?}"
            );
        }
    }
}

#[test]
fn an_env_that_is_not_an_object_blanks_nothing_and_the_run_still_starts() {
    let root = TempRoot::new();
    let (mut fx, board, key) = quick(&root, &[]);
    write_user_settings(&fx, r#"{ "env": ["MY_API_KEY"] }"#);
    let run = run_in(&mut fx, &board, &key, GuardMode::Contained);
    assert!(snapshot_env(&fx, &run).is_null());
    assert!(record_of(&mut fx, &run).env_blanked.is_empty());
}

#[test]
fn the_ask_everything_line_holds_only_the_one_exception_the_launch_line_grants_for_collide() {
    use collide_core::rules_block::rules_block;
    let tree = Tree::new();
    let spec = launch(GuardMode::AskEverything, &tree);
    // The launch line's own allow rule (`launch.rs` `ALLOWED_TOOLS`) is the only thing that lets a command run unasked.
    assert_eq!(
        value_of(&spec.argv, "--allowed-tools"),
        Some("Bash(collide:*)")
    );
    let settings = settings_of(tree.plan(GuardMode::AskEverything, &[], &[]));
    assert!(settings["permissions"].get("allow").is_none());
    assert_eq!(
        settings["sandbox"]["autoAllowBashIfSandboxed"],
        json!(false)
    );
    let block = rules_block(&tree.plan(GuardMode::AskEverything, &[], &[]));
    let line = block
        .lines()
        .find(|line| line.starts_with("- Asking:"))
        .unwrap();
    assert_eq!(line.matches("except").count(), 1, "{line}");
    assert!(
        line.contains("except commands that start with collide"),
        "{line}"
    );
}

#[cfg(windows)]
#[test]
fn the_places_windows_keeps_logins_and_browsers_in_are_denied_for_reads() {
    let tree = Tree::new();
    let rules = strings(&ask_everything(&tree)["permissions"]["deny"]);
    let home = super::common::in_a_rule(&real(&tree.path("home")));
    for row in collide_host::sandbox_plan::WINDOWS_HOME_ROWS {
        let rule = format!("Read(/{home}/{}/**)", row.path);
        assert!(rules.contains(&rule), "{rule} in {rules:?}");
    }
}

// ---- Linux ------------------------------------------------------------------------------------------------------

/// Measured on WSL 2 with Claude Code 2.1.358: with the subprocess scrub on, its sandbox let a command write to the home,
/// `/tmp` and the main checkout, and the switch for sockets opened every one.
#[cfg(target_os = "linux")]
#[test]
fn on_linux_the_settings_keep_the_scrub_and_the_sockets_off_and_deny_the_sign_in_by_name() {
    let tree = Tree::new();
    for settings in [contained(&tree), ask_everything(&tree)] {
        let sandbox = &settings["sandbox"];
        assert_eq!(sandbox["network"]["allowAllUnixSockets"], json!(false));
        let denied = sandbox["credentials"]["envVars"].as_array().unwrap();
        assert!(denied.contains(&json!({ "name": "ANTHROPIC_API_KEY", "mode": "deny" })));
        assert!(denied.iter().all(|entry| entry["mode"] == "deny"));
    }
}
