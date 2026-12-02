//! The base environment's capture (ts-0056-ag) over fake login shells. Each shell is a script the test writes into its
//! own folder under `/tmp`, so the user's real shell and profile are never run. The capture calls a shell as `$SHELL -l
//! -i -c <script>`, so a fake sees the script as its fourth argument and runs it with `eval "$4"`.

mod common;

use collide_core::adapter::EnvStrip;
use collide_host::base_env::{
    BaseEnvironment, CAPTURE_CAP_BYTES, CaptureOptions, CaptureSessions, EnvSource, FALLBACK_LANG,
};
use collide_host::clock::SystemClocks;
use common::TempRoot;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A capture with a short timeout and a small fallback environment, so a test never waits and never depends on the
/// environment of the process that runs it.
fn options(timeout: Duration) -> CaptureOptions {
    CaptureOptions {
        timeout,
        cap_bytes: CAPTURE_CAP_BYTES,
        fallback: BTreeMap::from([
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("USER".to_string(), "tester".to_string()),
        ]),
    }
}

fn capture(shell: &Path, options: &CaptureOptions) -> BaseEnvironment {
    BaseEnvironment::capture_with(shell.to_str().unwrap(), &SystemClocks, options)
}

fn reason_of(env: &BaseEnvironment) -> &str {
    match &env.source {
        EnvSource::Minimal { reason, .. } => reason,
        other => panic!("expected the minimal environment, got {other:?}"),
    }
}

/// How long a test waits for a process of its own to start or to end. The gates run on a loaded machine.
const PROCESS_WAIT: Duration = Duration::from_secs(15);

/// Kills, when the test ends, the sessions of the shells whose pids their scripts wrote: a shell that was not ended
/// does not outlive a failing test.
struct KillSessions(Vec<PathBuf>);

impl Drop for KillSessions {
    fn drop(&mut self) {
        for file in &self.0 {
            let pid = fs::read_to_string(file)
                .ok()
                .and_then(|text| text.trim().parse::<i32>().ok());
            if let Some(pid) = pid {
                // SAFETY: `killpg` takes two integers; the shell made its own session, so its pid is its group's id.
                unsafe {
                    libc::killpg(pid, libc::SIGKILL);
                }
            }
        }
    }
}

fn alive(pid: i32) -> bool {
    // SAFETY: `kill` with signal 0 sends nothing; it only asks whether the pid exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Waits for a process this test's fake shell started to be gone.
fn gone(pid: i32) -> bool {
    let deadline = Instant::now() + PROCESS_WAIT;
    while Instant::now() < deadline {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn pid_in(path: &Path) -> i32 {
    let deadline = Instant::now() + PROCESS_WAIT;
    while Instant::now() < deadline {
        if let Ok(text) = fs::read_to_string(path)
            && let Ok(pid) = text.trim().parse()
        {
            return pid;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("no pid in {}", path.display());
}

#[test]
fn a_login_shell_that_prints_its_environment_gives_it_back() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nexport COLLIDE_FAKE=from-the-profile\neval \"$4\"\n",
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert_eq!(
        env.vars.get("COLLIDE_FAKE").map(String::as_str),
        Some("from-the-profile")
    );
    assert_eq!(
        env.source,
        EnvSource::LoginShell {
            shell: shell.to_str().unwrap().to_string()
        }
    );
}

#[test]
fn the_shell_is_called_with_l_i_c_and_a_script_that_prints_env_0() {
    let dir = TempRoot::new();
    let args = dir.join("args");
    let shell = dir.script(
        "fake-shell",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$1 $2 $3\" > {}\nprintf '%s' \"$4\" > {}.script\neval \"$4\"\n",
            args.display(),
            args.display()
        ),
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert!(matches!(env.source, EnvSource::LoginShell { .. }));
    assert_eq!(fs::read_to_string(&args).unwrap().trim(), "-l -i -c");
    let script = fs::read_to_string(dir.join("args.script")).unwrap();
    assert!(script.contains("env -0"), "{script}");
}

#[test]
fn a_banner_before_the_marker_and_a_value_with_a_newline_are_read_correctly() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\necho 'welcome to the profile'\nexport MULTI='line one\nline two'\neval \"$4\"\necho 'goodbye'\n",
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert_eq!(
        env.vars.get("MULTI").map(String::as_str),
        Some("line one\nline two")
    );
    assert!(env.vars.keys().all(|k| !k.contains("welcome")));
}

#[test]
fn the_markers_are_new_for_each_capture() {
    let dir = TempRoot::new();
    let log = dir.join("scripts");
    let shell = dir.script(
        "fake-shell",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$4\" >> {}\neval \"$4\"\n",
            log.display()
        ),
    );
    capture(&shell, &options(Duration::from_secs(10)));
    capture(&shell, &options(Duration::from_secs(10)));
    let text = fs::read_to_string(&log).unwrap();
    let scripts: Vec<&str> = text.lines().collect();
    assert_eq!(scripts.len(), 2);
    assert_ne!(scripts[0], scripts[1], "the nonce is the same twice");
}

#[test]
fn stdin_is_dev_null_so_a_shell_that_reads_it_does_not_wait() {
    let dir = TempRoot::new();
    let shell = dir.script("fake-shell", "#!/bin/sh\ncat > /dev/null\neval \"$4\"\n");
    let start = Instant::now();
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert!(matches!(env.source, EnvSource::LoginShell { .. }));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_hung_shell_falls_back_to_the_minimal_environment_and_is_killed() {
    let dir = TempRoot::new();
    let pid_file = dir.join("pid");
    let child_file = dir.join("child");
    let shell = dir.script(
        "fake-shell",
        &format!(
            "#!/bin/sh\necho $$ > {}\nsleep 60 &\necho $! > {}\nsleep 60\n",
            pid_file.display(),
            child_file.display()
        ),
    );
    // On a loaded machine a shell can take longer to start than the capture waits, and is then killed before it writes
    // its pid. The timeout grows until the shell got as far as starting its child, so the kill is always checked.
    for timeout in [400, 2_000, 10_000].map(Duration::from_millis) {
        let _ = fs::remove_file(&pid_file);
        let _ = fs::remove_file(&child_file);
        let start = Instant::now();
        let env = capture(&shell, &options(timeout));
        assert!(
            start.elapsed() < timeout + Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
        assert!(
            reason_of(&env).contains("did not finish"),
            "{}",
            reason_of(&env)
        );
        assert_eq!(env.vars.get("USER").map(String::as_str), Some("tester"));
        let (Some(shell_pid), Some(child_pid)) = (pid_written(&pid_file), pid_written(&child_file))
        else {
            continue;
        };
        // The shell and what it started are in the session that was killed.
        assert!(gone(shell_pid), "the shell is still running");
        assert!(gone(child_pid), "its child is still running");
        return;
    }
    panic!("the fake shell never started its child, even when the capture waited 10 s");
}

/// The pid a script wrote, or `None` when it was killed before it wrote a whole one.
fn pid_written(path: &Path) -> Option<i32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[test]
fn what_the_shell_left_running_is_killed_after_the_capture_is_read() {
    let dir = TempRoot::new();
    let child_file = dir.join("child");
    let shell = dir.script(
        "fake-shell",
        &format!(
            "#!/bin/sh\nsleep 60 &\necho $! > {}\neval \"$4\"\nsleep 60\n",
            child_file.display()
        ),
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert!(matches!(env.source, EnvSource::LoginShell { .. }));
    assert!(
        gone(pid_in(&child_file)),
        "the shell's child is still running"
    );
}

#[test]
fn output_over_the_cap_falls_back_with_the_cap_in_the_reason() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nhead -c 1200000 /dev/zero | tr '\\0' 'a'\neval \"$4\"\n",
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    let reason = reason_of(&env);
    assert!(reason.contains("1048576"), "{reason}");
    assert!(!env.vars.contains_key("PATH") || env.vars["PATH"] == "/usr/bin:/bin");
}

#[test]
fn a_shell_that_exits_without_markers_falls_back_naming_the_status() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\necho 'no environment here'\nexit 3\n",
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    let reason = reason_of(&env);
    assert!(reason.contains("exit status 3"), "{reason}");
}

#[test]
fn a_shell_that_does_not_exist_falls_back_naming_it() {
    let env = BaseEnvironment::capture_with(
        "/nonexistent/collide-test-shell",
        &SystemClocks,
        &options(Duration::from_secs(10)),
    );
    let reason = reason_of(&env);
    assert!(
        reason.contains("/nonexistent/collide-test-shell"),
        "{reason}"
    );
    assert_eq!(
        env.source,
        EnvSource::Minimal {
            shell: Some("/nonexistent/collide-test-shell".to_string()),
            reason: reason.to_string()
        }
    );
}

#[test]
fn lang_is_set_when_the_login_shell_has_none() {
    let dir = TempRoot::new();
    let shell = dir.script("fake-shell", "#!/bin/sh\nunset LANG\neval \"$4\"\n");
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert_eq!(
        env.vars.get("LANG").map(String::as_str),
        Some(FALLBACK_LANG)
    );
}

#[test]
fn a_lang_the_shell_sets_is_kept() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nexport LANG=de_DE.UTF-8\neval \"$4\"\n",
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert_eq!(
        env.vars.get("LANG").map(String::as_str),
        Some("de_DE.UTF-8")
    );
}

#[test]
fn lang_is_set_on_the_minimal_environment_too() {
    let env = BaseEnvironment::capture_with(
        "/nonexistent/collide-test-shell",
        &SystemClocks,
        &options(Duration::from_secs(1)),
    );
    assert_eq!(
        env.vars.get("LANG").map(String::as_str),
        Some(FALLBACK_LANG)
    );
}

#[test]
fn a_child_gets_the_capture_minus_the_strips_plus_its_own() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nexport TERM_SESSION_ID=t ITERM_SESSION_ID=i XPC_FLAGS=0x0 XPC_SERVICE_NAME=x\nexport ADAPTER_SECRET_KEY=k ADAPTER_SECRET_URL=u KEEP=yes\neval \"$4\"\n",
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    let strip = EnvStrip {
        names: vec!["KEEP_NOT".to_string()],
        prefixes: vec!["ADAPTER_SECRET_".to_string()],
        ..EnvStrip::default()
    };
    let extra = BTreeMap::from([("COLLIDE_RUN".to_string(), "run-1".to_string())]);
    let child = env.for_child(&strip, &extra);
    for gone in [
        "TERM_SESSION_ID",
        "ITERM_SESSION_ID",
        "XPC_FLAGS",
        "XPC_SERVICE_NAME",
        "ADAPTER_SECRET_KEY",
        "ADAPTER_SECRET_URL",
    ] {
        assert!(!child.contains_key(gone), "{gone} reached the child");
    }
    assert_eq!(child.get("KEEP").map(String::as_str), Some("yes"));
    assert_eq!(child.get("COLLIDE_RUN").map(String::as_str), Some("run-1"));
}

#[test]
fn a_child_phase_keeps_the_environment_it_copied_when_a_newer_capture_is_made() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nexport GEN=$(cat \"$0.gen\")\neval \"$4\"\n",
    );
    fs::write(dir.join("fake-shell.gen"), "one").unwrap();
    let first = capture(&shell, &options(Duration::from_secs(10)));
    let running_phase = first.for_child(&EnvStrip::default(), &BTreeMap::new());
    fs::write(dir.join("fake-shell.gen"), "two").unwrap();
    let second = capture(&shell, &options(Duration::from_secs(10)));
    assert_eq!(running_phase.get("GEN").map(String::as_str), Some("one"));
    assert_eq!(second.vars.get("GEN").map(String::as_str), Some("two"));
    assert!(second.captured_at.nanos >= first.captured_at.nanos);
}

#[test]
fn a_child_never_gets_the_runtime_marker_the_capture_inherited_from_the_daemon() {
    let dir = TempRoot::new();
    // The daemon carries `COLLIDE_RUNTIME=1` and its login shell inherits it, so the capture holds it.
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nexport COLLIDE_RUNTIME=1 COLLIDE_DAEMON_ROOT=/the/daemon/root KEEP=yes\neval \"$4\"\n",
    );
    let env = capture(&shell, &options(Duration::from_secs(10)));
    assert_eq!(
        env.vars.get("COLLIDE_RUNTIME").map(String::as_str),
        Some("1"),
        "the capture holds the daemon's mark"
    );
    let child = env.for_child(&EnvStrip::default(), &BTreeMap::new());
    assert!(
        !child.contains_key("COLLIDE_RUNTIME"),
        "the mark reached the child"
    );
    assert_eq!(
        child.get("COLLIDE_DAEMON_ROOT").map(String::as_str),
        Some("/the/daemon/root"),
        "the daemon's root is how an agent's `collide` finds the daemon"
    );
    assert_eq!(child.get("KEEP").map(String::as_str), Some("yes"));
}

#[test]
fn a_child_never_gets_the_runtime_marker_the_minimal_environment_holds_either() {
    let dir = TempRoot::new();
    let shell = dir.script("fake-shell", "#!/bin/sh\nexit 1\n");
    let mut options = options(Duration::from_secs(10));
    options
        .fallback
        .insert("COLLIDE_RUNTIME".to_string(), "1".to_string());
    let env = capture(&shell, &options);
    assert!(matches!(env.source, EnvSource::Minimal { .. }));
    assert!(env.vars.contains_key("COLLIDE_RUNTIME"));
    let child = env.for_child(&EnvStrip::default(), &BTreeMap::new());
    assert!(!child.contains_key("COLLIDE_RUNTIME"));
}

#[test]
fn a_layer_over_the_base_never_gives_a_child_the_runtime_marker() {
    let dir = TempRoot::new();
    let shell = dir.script("fake-shell", "#!/bin/sh\nexport KEEP=yes\neval \"$4\"\n");
    let env = capture(&shell, &options(Duration::from_secs(10)));
    // A role's `env` reaches `for_child` as `extra`, after the strip.
    let role = BTreeMap::from([
        ("COLLIDE_RUNTIME".to_string(), "1".to_string()),
        ("ROLE_VAR".to_string(), "set".to_string()),
    ]);
    let child = env.for_child(&EnvStrip::default(), &role);
    assert!(
        !child.contains_key("COLLIDE_RUNTIME"),
        "a role gave the mark back"
    );
    assert_eq!(child.get("ROLE_VAR").map(String::as_str), Some("set"));
    assert_eq!(child.get("KEEP").map(String::as_str), Some("yes"));
}

// ---- the scrub (ts-0247-vb) ---------------------------------------------------------------------------------------

/// The eleven names of the scrub's criterion, each with a value that names its variable, so a test can look for a
/// value anywhere it should not be.
const ELEVEN: [(&str, &str); 11] = [
    ("GITHUB_TOKEN", "value-of-github-token"),
    ("GH_TOKEN", "value-of-gh-token"),
    ("AWS_PROFILE", "value-of-aws-profile"),
    ("MY_API_KEY", "value-of-my-api-key"),
    ("my_service_token", "value-of-my-service-token"),
    ("PGPASSWORD", "value-of-pgpassword"),
    ("DATABASE_URL", "value-of-database-url"),
    ("DEPLOY_PAT", "value-of-deploy-pat"),
    ("npm_config__auth", "value-of-npm-config-auth"),
    ("SSH_AUTH_SOCK", "value-of-ssh-auth-sock"),
    ("GATEWAY_API_KEY", "value-of-gateway-api-key"),
];

/// The ten of [`ELEVEN`] the scrub removes, sorted as the removed list is: byte order, so a lower-case name is last.
const TEN_SORTED: [&str; 10] = [
    "AWS_PROFILE",
    "DATABASE_URL",
    "DEPLOY_PAT",
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "MY_API_KEY",
    "PGPASSWORD",
    "SSH_AUTH_SOCK",
    "my_service_token",
    "npm_config__auth",
];

/// What claude keeps for itself, as the Claude adapter declares it.
fn adapter_like() -> EnvStrip {
    EnvStrip {
        names: vec!["AGENTCODE".to_string()],
        prefixes: vec!["AGENT_".to_string()],
        keep_prefixes: vec!["GATEWAY_".to_string()],
        ..EnvStrip::default()
    }
}

/// A capture of a fake login shell whose environment is [`ELEVEN`], the names in `more`, and `PATH`, `HOME` and `LANG`
/// of its own: `env -i` leaves nothing of the test process's environment, which the capture would otherwise inherit.
fn seeded(dir: &TempRoot, more: &[(&str, &str)]) -> BaseEnvironment {
    let seeds: String = ELEVEN
        .iter()
        .chain(more)
        .map(|(name, value)| format!(" '{name}={value}'"))
        .collect();
    let shell = dir.script(
        "fake-shell",
        &format!(
            "#!/bin/sh\nexec /usr/bin/env -i PATH=/usr/bin:/bin HOME=/home/tester LANG=en_US.UTF-8{seeds} \
             /bin/sh -c \"$4\"\n"
        ),
    );
    capture(&shell, &options(Duration::from_secs(10)))
}

fn none() -> BTreeMap<String, String> {
    BTreeMap::new()
}

#[test]
fn the_scrubbing_form_leaves_only_gateway_api_key_path_and_home_of_the_seeded_names() {
    let dir = TempRoot::new();
    let base = seeded(&dir, &[]);
    for (name, value) in ELEVEN {
        assert_eq!(
            base.vars.get(name).map(String::as_str),
            Some(value),
            "{name} was seeded"
        );
    }
    let child = base.for_scrubbed_child(&adapter_like(), &[], &none());
    let kept: Vec<&str> = ELEVEN
        .iter()
        .map(|(name, _)| *name)
        .chain(["PATH", "HOME"])
        .filter(|name| child.env.contains_key(*name))
        .collect();
    assert_eq!(kept, ["GATEWAY_API_KEY", "PATH", "HOME"]);
    assert_eq!(
        child.env.get("GATEWAY_API_KEY").map(String::as_str),
        Some("value-of-gateway-api-key")
    );
}

#[test]
fn the_removed_list_is_the_other_ten_sorted_and_holds_no_value() {
    let dir = TempRoot::new();
    let child = seeded(&dir, &[]).for_scrubbed_child(&adapter_like(), &[], &none());
    assert_eq!(child.removed, TEN_SORTED);
    for name in &child.removed {
        assert!(!name.contains("value-of"), "{name}");
    }
    assert!(!format!("{:?}", child.removed).contains("value-of"));
}

#[test]
fn a_name_on_the_keep_list_survives_and_is_not_in_the_removed_list() {
    let dir = TempRoot::new();
    let base = seeded(&dir, &[]);
    let keep = vec!["AWS_PROFILE".to_string(), "my_service_token".to_string()];
    let child = base.for_scrubbed_child(&adapter_like(), &keep, &none());
    assert_eq!(
        child.env.get("AWS_PROFILE").map(String::as_str),
        Some("value-of-aws-profile")
    );
    assert!(child.env.contains_key("my_service_token"));
    let rest: Vec<&str> = TEN_SORTED
        .iter()
        .copied()
        .filter(|name| !keep.iter().any(|kept| kept == name))
        .collect();
    assert_eq!(child.removed, rest);
}

#[test]
fn the_keep_list_matches_a_name_whole_and_in_its_case() {
    let dir = TempRoot::new();
    let base = seeded(&dir, &[]);
    let keep = vec![
        "aws_profile".to_string(),
        "AWS_".to_string(),
        "GH_TOKEN ".to_string(),
    ];
    let child = base.for_scrubbed_child(&adapter_like(), &keep, &none());
    assert_eq!(child.removed, TEN_SORTED);
}

#[test]
fn an_adapters_keep_names_and_prefixes_survive() {
    let dir = TempRoot::new();
    let base = seeded(&dir, &[("GATEWAY_AUTH_TOKEN", "t"), ("KUBECONFIG", "/k")]);
    let strip = EnvStrip {
        keep_names: vec!["KUBECONFIG".to_string()],
        ..adapter_like()
    };
    let child = base.for_scrubbed_child(&strip, &[], &none());
    assert!(child.env.contains_key("GATEWAY_AUTH_TOKEN"));
    assert!(child.env.contains_key("GATEWAY_API_KEY"));
    assert!(child.env.contains_key("KUBECONFIG"));
    assert_eq!(child.removed, TEN_SORTED);
}

#[test]
fn an_adapter_that_keeps_nothing_loses_all_eleven() {
    let dir = TempRoot::new();
    let child = seeded(&dir, &[]).for_scrubbed_child(&EnvStrip::default(), &[], &none());
    assert!(
        ELEVEN
            .iter()
            .all(|(name, _)| !child.env.contains_key(*name))
    );
    assert_eq!(child.removed.len(), 11);
}

#[test]
fn what_is_added_after_the_scrub_arrives_whatever_its_name() {
    let dir = TempRoot::new();
    let base = seeded(&dir, &[]);
    // An agent entry's `secrets`, a role's `env` and the adapter's own variables are layered over the scrubbed base.
    let extra = BTreeMap::from([
        ("DEPLOY_SECRET".to_string(), "from-the-keychain".to_string()),
        ("GITHUB_TOKEN".to_string(), "from-the-entry".to_string()),
        ("AWS_PROFILE".to_string(), "from-the-role".to_string()),
        ("COLLIDE_RUN".to_string(), "run-1".to_string()),
    ]);
    let child = base.for_scrubbed_child(&adapter_like(), &[], &extra);
    for (name, value) in &extra {
        assert_eq!(child.env.get(name), Some(value), "{name}");
    }
    assert!(!child.env.contains_key("GH_TOKEN"));
}

#[test]
fn a_name_the_adapter_strips_is_stripped_even_when_it_would_be_kept() {
    let dir = TempRoot::new();
    let base = seeded(&dir, &[("AGENT_CODE_OAUTH_TOKEN", "t"), ("AGENTCODE", "1")]);
    let strip = EnvStrip {
        names: vec!["GATEWAY_API_KEY".to_string()],
        ..adapter_like()
    };
    let child = base.for_scrubbed_child(&strip, &["AGENT_CODE_OAUTH_TOKEN".to_string()], &none());
    assert!(!child.env.contains_key("GATEWAY_API_KEY"));
    assert!(!child.env.contains_key("AGENT_CODE_OAUTH_TOKEN"));
    // The adapter's strip took them first, so the scrub never looked at them and the list is the scrub's own.
    assert_eq!(child.removed, TEN_SORTED);
}

#[test]
fn a_base_with_nothing_secret_shaped_has_an_empty_removed_list() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nexec /usr/bin/env -i PATH=/usr/bin:/bin HOME=/home/tester KEEP=yes /bin/sh -c \"$4\"\n",
    );
    let base = capture(&shell, &options(Duration::from_secs(10)));
    let child = base.for_scrubbed_child(&adapter_like(), &[], &none());
    assert!(child.removed.is_empty());
    assert_eq!(child.env.get("KEEP").map(String::as_str), Some("yes"));
}

#[test]
fn the_scrubbing_form_turns_git_sign_in_off_over_the_base_and_over_a_layer() {
    let dir = TempRoot::new();
    let base = seeded(
        &dir,
        &[
            ("GIT_CONFIG_COUNT", "2"),
            ("GIT_CONFIG_KEY_0", "credential.helper"),
            ("GIT_CONFIG_VALUE_0", "store"),
        ],
    );
    let layer = BTreeMap::from([("GIT_CONFIG_COUNT".to_string(), "0".to_string())]);
    for extra in [none(), layer] {
        let child = base.for_scrubbed_child(&adapter_like(), &[], &extra);
        assert_eq!(
            child.env.get("GIT_CONFIG_COUNT").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            child.env.get("GIT_CONFIG_KEY_0").map(String::as_str),
            Some("credential.helper")
        );
        assert_eq!(
            child.env.get("GIT_CONFIG_VALUE_0").map(String::as_str),
            Some("")
        );
    }
}

#[test]
fn the_scrubbing_form_never_gives_a_child_the_runtime_marker() {
    let dir = TempRoot::new();
    let base = seeded(&dir, &[("COLLIDE_RUNTIME", "1")]);
    let layer = BTreeMap::from([("COLLIDE_RUNTIME".to_string(), "1".to_string())]);
    let child = base.for_scrubbed_child(&adapter_like(), &[], &layer);
    assert!(!child.env.contains_key("COLLIDE_RUNTIME"));
}

#[test]
fn the_plain_form_still_gives_every_name_to_a_child_that_needs_the_persons_credentials() {
    // Git fetch, sources and the daemon's own work take `for_child`: nothing is scrubbed.
    let dir = TempRoot::new();
    let base = seeded(&dir, &[]);
    let child = base.for_child(&adapter_like(), &none());
    assert!(ELEVEN.iter().all(|(name, _)| child.contains_key(*name)));
    assert!(!child.contains_key("GIT_CONFIG_COUNT"));
}

// ---- a capture in flight when the daemon stops (ts-0165-ab) -----------------------------------------------------

#[test]
fn ending_the_sessions_kills_a_capture_that_is_still_running() {
    let dir = TempRoot::new();
    let pid_file = dir.join("pid");
    let child_file = dir.join("child");
    let cleanup = KillSessions(vec![pid_file.clone()]);
    let shell = dir.script(
        "fake-shell",
        &format!(
            "#!/bin/sh\necho $$ > {}\nsleep 60 &\necho $! > {}\nsleep 60\n",
            pid_file.display(),
            child_file.display()
        ),
    );
    let sessions = Arc::new(CaptureSessions::default());
    let running = {
        let sessions = sessions.clone();
        let shell = shell.to_str().unwrap().to_string();
        std::thread::spawn(move || {
            BaseEnvironment::capture_in(
                &shell,
                &SystemClocks,
                &options(Duration::from_secs(60)),
                &sessions,
            )
        })
    };
    let (shell_pid, child_pid) = (pid_in(&pid_file), pid_in(&child_file));
    sessions.end_all();
    let shell_ended = gone(shell_pid);
    let child_ended = gone(child_pid);
    // A shell that was not ended is killed here, so that the capture's thread returns and the test reports.
    drop(cleanup);
    let env = running.join().expect("the capture's thread ends");
    assert!(shell_ended, "the shell of the capture is still running");
    assert!(child_ended, "what the shell started is still running");
    assert!(reason_of(&env).contains("stopping"), "{}", reason_of(&env));
}

#[test]
fn a_capture_that_comes_after_the_sessions_ended_starts_no_shell() {
    let dir = TempRoot::new();
    let started = dir.join("started");
    let shell = dir.script(
        "fake-shell",
        &format!("#!/bin/sh\necho x > {}\neval \"$4\"\n", started.display()),
    );
    let sessions = CaptureSessions::default();
    sessions.end_all();
    let env = BaseEnvironment::capture_in(
        shell.to_str().unwrap(),
        &SystemClocks,
        &options(Duration::from_secs(10)),
        &sessions,
    );
    assert!(reason_of(&env).contains("stopping"), "{}", reason_of(&env));
    assert!(!started.exists(), "the shell ran");
}

#[test]
fn a_capture_that_finishes_before_the_sessions_end_is_unchanged() {
    let dir = TempRoot::new();
    let pid_file = dir.join("pid");
    let child_file = dir.join("child");
    let _cleanup = KillSessions(vec![pid_file.clone()]);
    let shell = dir.script(
        "fake-shell",
        &format!(
            "#!/bin/sh\necho $$ > {}\nexport COLLIDE_FAKE=read\nsleep 60 &\necho $! > {}\neval \"$4\"\nsleep 60\n",
            pid_file.display(),
            child_file.display()
        ),
    );
    let sessions = CaptureSessions::default();
    let env = BaseEnvironment::capture_in(
        shell.to_str().unwrap(),
        &SystemClocks,
        &options(Duration::from_secs(10)),
        &sessions,
    );
    sessions.end_all();
    assert!(
        matches!(env.source, EnvSource::LoginShell { .. }),
        "{:?}",
        env.source
    );
    assert_eq!(
        env.vars.get("COLLIDE_FAKE").map(String::as_str),
        Some("read")
    );
    // It was killed after reading, as before, and not left to `end_all`.
    assert!(
        gone(pid_in(&child_file)),
        "the shell's child is still running"
    );
}
