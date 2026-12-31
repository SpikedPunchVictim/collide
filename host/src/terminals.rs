//! The open views of agents' terminals (ts-0408-gp).
//!
//! A phase whose child has a terminal keeps it in its shim (0.2), so nothing here has to outlive the daemon. One view is
//! one connection to the shim's socket, apart from the one the phase's watcher holds: the shim answers `Attach` with
//! the last of the terminal's output and then sends every byte after it. Closing that connection is the detach.
//!
//! A view belongs to the client connection that opened it. Only that one may type through it, and it closes with it.
//! Every view of a terminal shows what any of them types, because the terminal's program echoes it to all.

use crate::os::net::UnixStream;
use crate::shim_link::{ConnectError, FrameReader, Next, ShimConnection, connect_shim, send};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use collide_core::owner::RunTerminalOutput;
use collide_core::shim::{DaemonMessage, ShimMessage, TERMINAL_PROTOCOL};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a shim may take to show its terminal, and a write to it may take.
const ATTACH_WAIT: Duration = Duration::from_secs(5);
/// How long a view that is closed may go on reading.
const POLL: Duration = Duration::from_millis(50);
/// "Reset to initial state" (RIS). A view that fell behind is sent the terminal's output again from the shim's buffer;
/// this before it clears what the client drew.
const RESET: &[u8] = b"\x1bc";

/// Why a view was not opened, or could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalError {
    /// The phase has no terminal, or its shim is from before terminals could be shown. The text is Collide's.
    Refused(String),
    /// No such view, or it is another connection's.
    NotOpen(String),
    /// What was typed is not base64.
    NotBase64,
    /// The shim is gone or does not answer.
    Gone(String),
}

struct View {
    connection: u64,
    socket: PathBuf,
    writer: Mutex<UnixStream>,
    closed: Arc<AtomicBool>,
}

/// A view whose replay has been read. [`Opened::follow`] sends what comes after it.
pub struct Opened {
    pub terminal: String,
    /// The last of the terminal's output, as base64.
    pub replay: String,
    reader: FrameReader,
    closed: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Terminals {
    views: Mutex<HashMap<String, Arc<View>>>,
    next: AtomicU64,
}

impl Terminals {
    fn views(&self) -> MutexGuard<'_, HashMap<String, Arc<View>>> {
        self.views.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Opens a view, for `connection`, of the terminal of the shim at `socket`, and makes the terminal `cols` by `rows`.
    pub fn open(
        &self,
        connection: u64,
        socket: &Path,
        cols: u16,
        rows: u16,
    ) -> Result<Opened, TerminalError> {
        wait_for_socket(socket);
        let ShimConnection {
            mut writer,
            mut reader,
            protocol,
            ..
        } = connect_shim(socket, POLL, ATTACH_WAIT, |waited| waited < ATTACH_WAIT)
            .map_err(|failure| not_connected(failure.error))?;
        if protocol < TERMINAL_PROTOCOL {
            return Err(TerminalError::Refused(
                "this session was started by an older Collide, which cannot show its terminal"
                    .to_string(),
            ));
        }
        // The size first, so the program has drawn for this view by the time it is shown.
        for message in [
            DaemonMessage::Resize { cols, rows },
            DaemonMessage::Attach {},
        ] {
            send(&mut writer, &message).map_err(|e| TerminalError::Gone(e.to_string()))?;
        }
        let replay = first_replay(&mut reader)?;
        let terminal = format!("t{}", self.next.fetch_add(1, Ordering::SeqCst) + 1);
        let closed = Arc::new(AtomicBool::new(false));
        self.views().insert(
            terminal.clone(),
            Arc::new(View {
                connection,
                socket: socket.to_path_buf(),
                writer: Mutex::new(writer),
                closed: closed.clone(),
            }),
        );
        Ok(Opened {
            terminal,
            replay,
            reader,
            closed,
        })
    }

    pub fn input(&self, connection: u64, terminal: &str, data: &str) -> Result<(), TerminalError> {
        // Read here, so that a mistake is the caller's answer and not a line the shim sends the view's reader.
        BASE64.decode(data).map_err(|_| TerminalError::NotBase64)?;
        self.tell(
            connection,
            terminal,
            &DaemonMessage::TerminalInput {
                data: data.to_string(),
            },
        )
    }

    pub fn resize(
        &self,
        connection: u64,
        terminal: &str,
        cols: u16,
        rows: u16,
    ) -> Result<(), TerminalError> {
        self.tell(connection, terminal, &DaemonMessage::Resize { cols, rows })
    }

    fn tell(
        &self,
        connection: u64,
        terminal: &str,
        message: &DaemonMessage,
    ) -> Result<(), TerminalError> {
        let view = self.view_of(connection, terminal)?;
        let mut writer = view.writer.lock().unwrap_or_else(|e| e.into_inner());
        send(&mut writer, message).map_err(|e| TerminalError::Gone(e.to_string()))
    }

    fn view_of(&self, connection: u64, terminal: &str) -> Result<Arc<View>, TerminalError> {
        self.views()
            .get(terminal)
            .filter(|view| view.connection == connection)
            .cloned()
            .ok_or_else(|| TerminalError::NotOpen(terminal.to_string()))
    }

    /// Closes the view. The session goes on in its shim.
    pub fn detach(&self, connection: u64, terminal: &str) -> Result<(), TerminalError> {
        let view = self.view_of(connection, terminal)?;
        view.closed.store(true, Ordering::SeqCst);
        self.views().remove(terminal);
        Ok(())
    }

    /// Whether any open view is attached to the shim at `socket`.
    pub fn has_view(&self, socket: &Path) -> bool {
        self.views()
            .values()
            .any(|view| !view.closed.load(Ordering::SeqCst) && view.socket == socket)
    }

    /// Closes every view of a client connection that has ended.
    pub fn close_connection(&self, connection: u64) {
        self.views().retain(|_, view| {
            if view.connection == connection {
                view.closed.store(true, Ordering::SeqCst);
            }
            view.connection != connection
        });
    }

    /// Sends the view's output to `send_output` until the view is closed (as it is when its connection ends),
    /// `send_output` answers `false`, or the session ends. It blocks: it has a thread of its own.
    pub fn follow(
        &self,
        opened: Opened,
        send_output: impl Fn(&AtomicBool, RunTerminalOutput) -> bool,
    ) {
        let Opened {
            terminal,
            mut reader,
            closed,
            ..
        } = opened;
        while !closed.load(Ordering::SeqCst) {
            let data = match reader.read_next::<ShimMessage>() {
                Ok(Next::Message(ShimMessage::TerminalOutput { data })) => data,
                Ok(Next::Message(ShimMessage::TerminalReplay { data })) => after_reset(&data),
                Ok(Next::Message(ShimMessage::Exited { .. })) => break,
                Ok(Next::Message(_) | Next::Idle) => continue,
                Ok(Next::Closed { .. }) | Err(_) => break,
            };
            let output = RunTerminalOutput {
                terminal: terminal.clone(),
                data,
            };
            if !send_output(&closed, output) {
                break;
            }
        }
        self.views().remove(&terminal);
    }
}

fn after_reset(replay: &str) -> String {
    let mut bytes = RESET.to_vec();
    bytes.extend(BASE64.decode(replay).unwrap_or_default());
    BASE64.encode(bytes)
}

/// A phase is running as soon as its shim is started, which is a moment before the shim listens. A socket that does not
/// come is the connection's error to tell.
fn wait_for_socket(socket: &Path) {
    let until = Instant::now() + ATTACH_WAIT;
    while !socket.exists() && Instant::now() < until {
        std::thread::sleep(POLL);
    }
}

fn not_connected(error: ConnectError) -> TerminalError {
    TerminalError::Gone(error.to_string())
}

fn first_replay(reader: &mut FrameReader) -> Result<String, TerminalError> {
    let until = Instant::now() + ATTACH_WAIT;
    while Instant::now() < until {
        match reader.read_next::<ShimMessage>() {
            Ok(Next::Message(ShimMessage::TerminalReplay { data })) => return Ok(data),
            Ok(Next::Message(ShimMessage::Failed { message })) => {
                return Err(TerminalError::Refused(message));
            }
            Ok(Next::Message(_) | Next::Idle) => {}
            Ok(Next::Closed { .. }) => {
                return Err(TerminalError::Gone("the session has ended".to_string()));
            }
            Err(error) => return Err(TerminalError::Gone(error.to_string())),
        }
    }
    Err(TerminalError::Gone(
        "the session did not show its terminal in time".to_string(),
    ))
}
