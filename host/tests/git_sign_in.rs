//! Git's own sign-in, turned off for an agent's child (ts-0247-vb; 0.2, open question 33), measured with the real `git`
//! binary and no network. `git credential fill` is what the keychain helper answers: `ts-0243-zv` found it returning a
//! stored password to a sandboxed Bash.
//!
//! The helpers here are two scripts that write a marker file when git runs them and print nothing, so git asks the
//! next one and, in the end, fails to fill: the markers say which helpers ran. One is named in the `.gitconfig` of a
//! temp `HOME`, the other in a temp file that `GIT_CONFIG_SYSTEM` names, as the keychain helper usually is in git's
//! system config. Each test clears the environment, so neither the person's home nor their system config is read.
//! The control runs the same git without the `GIT_CONFIG_*` triple and shows that both helpers do run.

mod common;

use collide_host::base_env::GIT_SIGN_IN_OFF;
use common::TempRoot;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How long a test waits for git. Git here cannot prompt (`GIT_TERMINAL_PROMPT=0`), so it ends at once; the deadline
/// is for a loaded machine and a bug.
const GIT_WAIT: Duration = Duration::from_secs(15);

/// Kills and reaps its child when it is dropped, so a test that fails first leaves no git behind.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Setup {
    root: TempRoot,
    global_marker: PathBuf,
    system_marker: PathBuf,
}

impl Setup {
    fn new() -> Setup {
        let root = TempRoot::new();
        let home = root.join("home");
        fs::create_dir(&home).unwrap();
        let marker = |name: &str| root.join(&format!("{name}.ran"));
        let (global_marker, system_marker) = (marker("global"), marker("system"));
        for (name, marker) in [("global", &global_marker), ("system", &system_marker)] {
            root.script(
                &format!("{name}-helper"),
                &format!(
                    "#!/bin/sh\ncat > /dev/null\necho ran > '{}'\n",
                    marker.display()
                ),
            );
        }
        fs::write(
            home.join(".gitconfig"),
            format!(
                "[credential]\n\thelper = !{}\n",
                common::with_slashes(root.join("global-helper").to_str().unwrap())
            ),
        )
        .unwrap();
        fs::write(
            root.join("system.gitconfig"),
            format!(
                "[credential]\n\thelper = !{}\n",
                common::with_slashes(root.join("system-helper").to_str().unwrap())
            ),
        )
        .unwrap();
        Setup {
            root,
            global_marker,
            system_marker,
        }
    }

    /// Runs `git credential fill` for a host that does not exist, with `extra` added to a cleared environment, and
    /// waits for it to end. It fails to fill, which is the point: no helper gave it a password.
    fn fill(&self, extra: &[(String, String)]) {
        let mut command = Command::new("git");
        command
            .args(["credential", "fill"])
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.root.join("home"))
            .env("GIT_CONFIG_SYSTEM", self.root.join("system.gitconfig"))
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .envs(extra.iter().map(|(k, v)| (k, v)))
            .current_dir(self.root.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut git = Reaped(command.spawn().expect("git runs"));
        let mut stdin = git.0.stdin.take().expect("piped");
        stdin
            .write_all(b"protocol=https\nhost=git-sign-in.example.invalid\n\n")
            .expect("git reads its input");
        drop(stdin);
        let deadline = Instant::now() + GIT_WAIT;
        while git.0.try_wait().expect("git can be waited for").is_none() {
            assert!(Instant::now() < deadline, "git credential fill did not end");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn the_triple() -> Vec<(String, String)> {
    GIT_SIGN_IN_OFF
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

fn ran(marker: &Path) -> bool {
    marker.exists()
}

#[test]
fn without_the_triple_the_helper_of_the_home_and_the_helper_of_the_system_config_both_run() {
    let setup = Setup::new();
    setup.fill(&[]);
    assert!(
        ran(&setup.global_marker),
        "the home's helper did not run: the control is broken"
    );
    assert!(
        ran(&setup.system_marker),
        "the system's helper did not run: the control is broken"
    );
}

#[test]
fn with_the_triple_neither_helper_runs() {
    let setup = Setup::new();
    setup.fill(&the_triple());
    assert!(
        !ran(&setup.global_marker),
        "the helper of the home's .gitconfig ran"
    );
    assert!(
        !ran(&setup.system_marker),
        "the helper of the system config ran"
    );
}

#[test]
fn the_triple_is_what_the_scrubbing_form_gives_a_child() {
    let dir = TempRoot::new();
    let shell = dir.script(
        "fake-shell",
        "#!/bin/sh\nexec /usr/bin/env -i PATH=/usr/bin:/bin HOME=/home/tester /bin/sh -c \"$4\"\n",
    );
    let base = collide_host::base_env::BaseEnvironment::capture_with(
        shell.to_str().unwrap(),
        &collide_host::clock::SystemClocks,
        &collide_host::base_env::CaptureOptions {
            timeout: Duration::from_secs(10),
            cap_bytes: collide_host::base_env::CAPTURE_CAP_BYTES,
            fallback: Default::default(),
        },
    );
    let child = base.for_scrubbed_child(&Default::default(), &[], &Default::default());
    let from_the_child: Vec<(String, String)> = child
        .env
        .into_iter()
        .filter(|(name, _)| name.starts_with("GIT_CONFIG_"))
        .collect();
    assert_eq!(from_the_child, the_triple());
}
