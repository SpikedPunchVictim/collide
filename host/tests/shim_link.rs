//! The shim's side of the link, inside the test process (ts-0057-ck): a real [`Shim`] over a python3 child, with a
//! [`ShimLink`] on its socket. What is checked here and not in `link_process.rs`: the uid check (a link told that the
//! daemon is another user refuses the connection), the socket directory's rules, and the socket removed when the link
//! ends. The messages themselves, over a real `collide shim` process, are `link_process.rs`.

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use collide_core::shim::{DaemonMessage, SHIM_PROTOCOL, ShimMessage};
use collide_host::os::net::UnixStream;
use collide_host::shim::{
    ChildStdio, Limits, LinkOptions, Shim, ShimError, ShimLink, ShimSpec, files,
};
use collide_host::shim_link::{FrameReader, Next, ShimConnection, connect_shim, send};
use collide_host::sysproc;
use common::{TempRoot, kill_child_of};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A shim in a run directory under the test's root, whose child waits for stdin to close. `Drop` ends the child.
struct InProcess {
    dir: PathBuf,
    shim: Arc<Shim>,
}

impl InProcess {
    fn start(dir: &Path) -> InProcess {
        InProcess::with(dir, ChildStdio::Pipes, "import sys; sys.stdin.read()")
    }

    fn with(dir: &Path, stdio: ChildStdio, script: &str) -> InProcess {
        fs::create_dir_all(dir).unwrap();
        let spec = ShimSpec {
            program: common::python().into(),
            args: vec!["-c".into(), script.into()],
            env: BTreeMap::from([("PATH".to_string(), common::SYSTEM_PATH.to_string())]),
            cwd: dir.to_path_buf(),
            run_dir: dir.to_path_buf(),
            stdio,
            daemon: None,
            containment: None,
        };
        let shim = Arc::new(Shim::start(&spec, Limits::default()).expect("the shim starts"));
        InProcess {
            dir: dir.to_path_buf(),
            shim,
        }
    }
}

impl Drop for InProcess {
    fn drop(&mut self) {
        // The child ends, and the shim is taken, so nothing is left running.
        kill_child_of(&self.dir);
        let _ = self.shim.finish();
    }
}

fn socket_of(dir: &Path) -> PathBuf {
    dir.join(files::SOCKET_DIR).join(files::SOCKET)
}

fn next(reader: &mut FrameReader, within: Duration) -> Option<ShimMessage> {
    let until = Instant::now() + within;
    loop {
        match reader.read_next::<ShimMessage>().expect("a frame") {
            Next::Message(message) => return Some(message),
            Next::Idle => assert!(Instant::now() < until, "nothing came"),
            Next::Closed { .. } => return None,
        }
    }
}

#[test]
fn a_connection_is_answered_with_hello_and_the_socket_goes_when_the_link_ends() {
    let root = TempRoot::new();
    let run = InProcess::start(&root.join("d1"));
    let link = ShimLink::start(run.shim.clone(), &run.dir, LinkOptions::default()).unwrap();
    assert_eq!(link.socket(), socket_of(&run.dir));
    let stream = UnixStream::connect(link.socket()).unwrap();
    let mut reader = FrameReader::new(stream, Duration::from_millis(50));
    assert_eq!(
        next(&mut reader, Duration::from_secs(5)),
        Some(ShimMessage::Hello {
            protocol: SHIM_PROTOCOL
        })
    );
    drop(link);
    assert!(!socket_of(&run.dir).exists());
    assert!(!run.dir.join(files::SOCKET_DIR).exists());
}

#[test]
fn a_connection_from_another_uid_is_refused_before_anything_is_said() {
    let root = TempRoot::new();
    let run = InProcess::start(&root.join("d1"));
    // The link is told its user is someone else, so the real peer, this process, is a foreign uid to it.
    let options = LinkOptions {
        uid: sysproc::daemon_uid().wrapping_add(1),
        ..LinkOptions::default()
    };
    let link = ShimLink::start(run.shim.clone(), &run.dir, options).unwrap();
    let stream = UnixStream::connect(link.socket()).unwrap();
    let mut reader = FrameReader::new(stream, Duration::from_millis(50));
    assert_eq!(
        next(&mut reader, Duration::from_secs(5)),
        None,
        "no Hello, only a close"
    );
    assert_eq!(link.connections(), 0);
}

#[test]
fn a_socket_directory_that_is_not_private_is_refused() {
    let root = TempRoot::new();
    let run = InProcess::start(&root.join("d1"));
    let dir = run.dir.join(files::SOCKET_DIR);
    fs::create_dir(&dir).unwrap();
    common::open_to_others(&dir);
    let Err(error) = ShimLink::start(run.shim.clone(), &run.dir, LinkOptions::default()) else {
        panic!("a directory of mode 0755 is not taken");
    };
    let message = error.to_string();
    assert!(
        message.contains("0755") && message.contains("0700"),
        "{message}"
    );
    assert!(matches!(error, ShimError::Write { .. }));
}

#[test]
fn a_socket_path_over_the_limit_is_refused_naming_the_path() {
    let root = TempRoot::new();
    let long = root.join(&"x".repeat(100));
    let run = InProcess::start(&long);
    let Err(error) = ShimLink::start(run.shim.clone(), &run.dir, LinkOptions::default()) else {
        panic!("a path over 103 bytes is not taken");
    };
    let message = error.to_string();
    assert!(
        message.contains(if cfg!(windows) { "107" } else { "103" }),
        "{message}"
    );
}

#[test]
fn a_foreign_message_is_never_taken_for_the_daemons_welcome() {
    // The shim only speaks once the daemon has said `Welcome`: a `CloseStdin` as the first message ends nothing.
    let root = TempRoot::new();
    let run = InProcess::start(&root.join("d1"));
    let link = ShimLink::start(run.shim.clone(), &run.dir, LinkOptions::default()).unwrap();
    let mut stream = UnixStream::connect(link.socket()).unwrap();
    let mut reader = FrameReader::new(stream.try_clone().unwrap(), Duration::from_millis(50));
    assert!(matches!(
        next(&mut reader, Duration::from_secs(5)),
        Some(ShimMessage::Hello { .. })
    ));
    use std::io::Write;
    stream
        .write_all(&collide_core::frame::encode_message(&DaemonMessage::CloseStdin {}).unwrap())
        .unwrap();
    assert_eq!(next(&mut reader, Duration::from_secs(5)), None);
    // The child still runs: its stdin was not closed.
    assert!(run.shim.write_to_child(b"x").is_ok());
}

/// A killed daemon's last write may still be in the socket when the next one connects. The next one is greeted only
/// once the write is journaled, so it does not send it a second time (ts-0369-dh).
#[test]
fn a_new_connection_is_greeted_after_an_earlier_ones_writes_are_journaled() {
    use std::io::Write;
    let root = TempRoot::new();
    let run = InProcess::start(&root.join("d1"));
    let link = ShimLink::start(run.shim.clone(), &run.dir, LinkOptions::default()).unwrap();
    // Larger than a socket's buffer is not needed: the message only has to be unread when the next daemon connects.
    for round in 0..20 {
        let mut old = UnixStream::connect(link.socket()).unwrap();
        let mut reader = FrameReader::new(old.try_clone().unwrap(), Duration::from_millis(50));
        assert!(next(&mut reader, Duration::from_secs(5)).is_some());
        let marker = format!("write-{round};");
        let mut sent = collide_core::frame::encode_message(&DaemonMessage::Welcome {
            protocol: SHIM_PROTOCOL,
        })
        .unwrap();
        sent.extend(
            collide_core::frame::encode_message(&DaemonMessage::Write {
                data: marker.clone(),
            })
            .unwrap(),
        );
        old.write_all(&sent).unwrap();
        drop((old, reader));

        let new = UnixStream::connect(link.socket()).unwrap();
        let mut reader = FrameReader::new(new, Duration::from_millis(50));
        assert!(next(&mut reader, Duration::from_secs(5)).is_some());
        let journal = fs::read(run.dir.join(files::JOURNAL)).unwrap();
        assert!(
            journal
                .windows(marker.len())
                .any(|bytes| bytes == marker.as_bytes()),
            "round {round}: greeted before {marker} was journaled"
        );
    }
}

// The terminal (ts-0408-gp).

const TERMINAL: ChildStdio = ChildStdio::Pty { rows: 24, cols: 80 };

/// Answers each line it reads with `<line>`, and `size` with the terminal's size.
const ECHO: &str = r#"
import os, sys, tty
tty.setraw(0)
os.write(1, b"ready;")
line = b""
while True:
    byte = os.read(0, 1)
    if byte != b"\n":
        line += byte
        continue
    if line == b"size":
        size = os.get_terminal_size()
        os.write(1, b"%dx%d;" % (size.columns, size.lines))
    elif line == b"flood":
        os.write(1, b"")
        for n in range(300000):
            os.write(1, b"%07d;" % n)
        os.write(1, b"done;")
    elif line == b"exit":
        os.write(1, b"x" * 200000 + b"bye;")
        sys.exit(0)
    else:
        os.write(1, b"<" + line + b">;")
    line = b""
"#;

/// One connection that follows a terminal, and the screen it would draw: a replay starts it over.
struct Viewer {
    link: ShimConnection,
    screen: Vec<u8>,
    replays: usize,
    ended: bool,
}

impl Viewer {
    fn attach(link: &ShimLink) -> Viewer {
        let wait = Duration::from_secs(5);
        let connected = connect_shim(link.socket(), Duration::from_millis(20), wait, |_| true);
        let mut link = connected.map_err(|failed| failed.error).unwrap();
        send(&mut link.writer, &DaemonMessage::Attach {}).unwrap();
        Viewer {
            link,
            screen: Vec::new(),
            replays: 0,
            ended: false,
        }
    }

    fn say(&mut self, line: &str) {
        let data = BASE64.encode(format!("{line}\n"));
        send(
            &mut self.link.writer,
            &DaemonMessage::TerminalInput { data },
        )
        .unwrap();
    }

    fn turn(&mut self) {
        match self
            .link
            .reader
            .read_next::<ShimMessage>()
            .expect("a frame")
        {
            Next::Message(ShimMessage::TerminalReplay { data }) => {
                self.screen = BASE64.decode(data).unwrap();
                self.replays += 1;
            }
            Next::Message(ShimMessage::TerminalOutput { data }) => {
                assert!(self.replays > 0, "output came before the replay");
                self.screen.extend(BASE64.decode(data).unwrap());
            }
            Next::Message(ShimMessage::Exited { .. }) => self.ended = true,
            Next::Message(ShimMessage::Failed { message }) => panic!("{message}"),
            _ => {}
        }
    }

    /// Reads until the screen ends with `text`.
    fn until(&mut self, text: &str) {
        let limit = Instant::now() + Duration::from_secs(20);
        while !self.screen.ends_with(text.as_bytes()) {
            assert!(Instant::now() < limit, "the screen never ended with {text}");
            self.turn();
        }
    }
}

fn terminal(root: &TempRoot) -> (InProcess, ShimLink) {
    let run = InProcess::with(&root.join("t1"), TERMINAL, ECHO);
    let link = ShimLink::start(run.shim.clone(), &run.dir, LinkOptions::default()).unwrap();
    (run, link)
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a raw terminal is of Unix, and a console draws with its own sequences; tests/windows_platform.rs has its size"
)]
fn a_view_opened_again_shows_all_of_the_session_once_and_goes_on() {
    let root = TempRoot::new();
    let (_run, link) = terminal(&root);
    let mut first = Viewer::attach(&link);
    first.until("ready;");
    first.say("one");
    first.until("<one>;");
    drop(first);
    let mut second = Viewer::attach(&link);
    second.until("<one>;");
    second.say("two");
    second.until("<two>;");
    assert_eq!(second.screen, b"ready;<one>;<two>;");
    assert_eq!(second.replays, 1);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a raw terminal is of Unix, and a console draws with its own sequences; tests/windows_platform.rs has its size"
)]
fn two_views_see_the_same_output() {
    let root = TempRoot::new();
    let (_run, link) = terminal(&root);
    let (mut one, mut two) = (Viewer::attach(&link), Viewer::attach(&link));
    one.until("ready;");
    one.say("hello");
    one.until("<hello>;");
    two.until("<hello>;");
    assert_eq!(one.screen, two.screen);
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a raw terminal is of Unix, and a console draws with its own sequences; tests/windows_platform.rs has its size"
)]
fn a_resize_reaches_the_program() {
    let root = TempRoot::new();
    let (_run, link) = terminal(&root);
    let mut view = Viewer::attach(&link);
    view.until("ready;");
    let size = DaemonMessage::Resize {
        cols: 132,
        rows: 50,
    };
    send(&mut view.link.writer, &size).unwrap();
    view.say("size");
    view.until("132x50;");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a raw terminal is of Unix, and a console draws with its own sequences; tests/windows_platform.rs has its size"
)]
fn a_view_that_does_not_read_through_a_flood_ends_at_what_the_terminal_shows() {
    let root = TempRoot::new();
    let (run, link) = terminal(&root);
    let mut view = Viewer::attach(&link);
    view.until("ready;");
    view.say("flood");
    let limit = Instant::now() + Duration::from_secs(20);
    while !run.shim.ring_snapshot().ends_with(b"done;") {
        assert!(Instant::now() < limit, "the flood never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    view.until("done;");
    let kept = run.shim.ring_snapshot();
    assert!(view.screen.ends_with(&kept) || kept.ends_with(&view.screen));
    // No number is missing or twice after the first whole one.
    let text = String::from_utf8(view.screen).unwrap();
    let numbers: Vec<u32> = text
        .split(';')
        .skip(1)
        .filter_map(|part| part.parse().ok())
        .collect();
    assert!(numbers.windows(2).all(|pair| pair[1] == pair[0] + 1));
}

#[test]
#[cfg_attr(
    windows,
    ignore = "a raw terminal is of Unix, and a console draws with its own sequences; tests/windows_platform.rs has its size"
)]
fn the_last_output_comes_before_the_exit() {
    let root = TempRoot::new();
    let (run, link) = terminal(&root);
    let mut view = Viewer::attach(&link);
    view.until("ready;");
    view.say("exit");
    let outcome = run.shim.finish().unwrap();
    link.publish_exit(outcome.keeper);
    let limit = Instant::now() + Duration::from_secs(10);
    while !view.ended {
        assert!(Instant::now() < limit, "the exit never came");
        view.turn();
    }
    assert!(view.screen.ends_with(b"xbye;"));
}

#[test]
fn a_child_without_a_terminal_refuses_a_view() {
    let root = TempRoot::new();
    let run = InProcess::start(&root.join("d1"));
    let link = ShimLink::start(run.shim.clone(), &run.dir, LinkOptions::default()).unwrap();
    let mut view = Viewer::attach(&link);
    assert_eq!(
        next(&mut view.link.reader, Duration::from_secs(5)),
        Some(ShimMessage::Failed {
            message: "the child has no terminal".into()
        })
    );
}
