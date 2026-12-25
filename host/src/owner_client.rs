//! A client of the daemon's owner socket (0.2, The wire): what the CLI uses to ask the daemon for something. It
//! connects, reads the token from the token file (which [`crate::auth::read_token_file`] checks for mode `0600`), sends
//! `initialize`, and then makes calls one at a time, each answered before the next is sent. The messages are `core`'s
//! ([`collide_core::owner`]); the server is [`crate::daemon`].

use crate::auth;
use crate::daemon::DaemonPaths;
use crate::os::net::UnixStream;
use crate::run_token;
use collide_core::change::{Actor, ActorKind};
use collide_core::owner::{
    JsonRpc2, MAX_MESSAGE_BYTES, Notification, OWNER_PROTOCOL, OwnerInitializeParams,
    OwnerInitializeResult, Request, RequestId, Response, RpcError, encode_line,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::VecDeque;
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::Duration;

/// Why a call to the daemon did not give a result.
#[derive(Debug)]
pub enum ClientError {
    /// The socket, the token file or a read or write failed; `context` says which.
    Io { context: String, source: io::Error },
    /// The daemon answered with an error.
    Rpc(RpcError),
    /// The daemon's answer was not what the protocol says.
    Protocol(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Io { context, source } => write!(f, "{context}: {source}"),
            ClientError::Rpc(error) => write!(f, "the daemon said: {}", error.message),
            ClientError::Protocol(message) => {
                write!(f, "the daemon's answer was not readable: {message}")
            }
        }
    }
}

impl std::error::Error for ClientError {}

/// What reading the next notice found.
#[derive(Debug)]
pub enum Incoming {
    Notice(Notification),
    /// Nothing came within the wait ([`OwnerClient::set_read_wait`]).
    Quiet,
    /// The daemon ended the stream: it closed the connection, after the notices it had already sent.
    Closed,
}

/// What the daemon sent on a connection that was split ([`OwnerClient::split`]).
#[derive(Debug)]
pub enum OwnerMessage {
    Notice(Notification),
    /// The answer to a request [`OwnerSender::send`] sent, which its id names.
    Answer(Response),
}

/// The sending half of a split connection. Dropping it closes the connection, which ends the other half.
pub struct OwnerSender {
    writer: UnixStream,
    next_id: i64,
}

impl OwnerSender {
    /// Sends one request and does not wait. Its answer comes on the [`OwnerReceiver`] with the id this returns.
    pub fn send<P: Serialize>(&mut self, method: &str, params: &P) -> Result<i64, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        send_request(&mut self.writer, id, method, params)?;
        Ok(id)
    }

    /// The id the next [`OwnerSender::send`] will use, for a caller that must be ready before the answer can come.
    pub fn next_id(&self) -> i64 {
        self.next_id
    }
}

impl Drop for OwnerSender {
    fn drop(&mut self) {
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
    }
}

/// The receiving half of a split connection.
pub struct OwnerReceiver {
    reader: BufReader<UnixStream>,
    partial: String,
    waiting: VecDeque<Notification>,
}

impl OwnerReceiver {
    /// The next message, waiting for as long as it takes. `None` when the connection has ended.
    pub fn next_message(&mut self) -> Result<Option<OwnerMessage>, ClientError> {
        if let Some(notice) = self.waiting.pop_front() {
            return Ok(Some(OwnerMessage::Notice(notice)));
        }
        loop {
            match read_message(&mut self.reader, &mut self.partial) {
                Ok(Some(line)) => {
                    return match serde_json::from_str::<Notification>(&line) {
                        Ok(notice) => Ok(Some(OwnerMessage::Notice(notice))),
                        Err(_) => serde_json::from_str::<Response>(&line)
                            .map(|answer| Some(OwnerMessage::Answer(answer)))
                            .map_err(|e| ClientError::Protocol(e.to_string())),
                    };
                }
                Ok(None) => return Ok(None),
                Err(ClientError::Io { source, .. }) if would_wait(&source) => {}
                Err(error) => return Err(error),
            }
        }
    }
}

/// One connection that has done `initialize`.
pub struct OwnerClient {
    writer: UnixStream,
    reader: BufReader<UnixStream>,
    next_id: i64,
    /// The start of a notice that a wait that ran out left ([`OwnerClient::next_notice`]).
    partial: String,
    /// Notices that came while a call waited for its answer, for [`OwnerClient::next_notice`].
    waiting: VecDeque<Notification>,
    /// Who the daemon took this connection for, as `initialize` answered.
    actor: Actor,
}

impl OwnerClient {
    /// Connects to the daemon at `paths.socket` and initializes as `client` (a name for the daemon's log).
    pub fn connect(paths: &DaemonPaths, client: &str) -> Result<OwnerClient, ClientError> {
        OwnerClient::connect_as(paths, client, false)
    }

    /// Like [`OwnerClient::connect`], with `defaults` asking for Start with defaults: the daemon reads only the Default
    /// layer, the built-in packs and the built-in views for this connection, and refuses its writes.
    pub fn connect_as(
        paths: &DaemonPaths,
        client: &str,
        defaults: bool,
    ) -> Result<OwnerClient, ClientError> {
        let run = std::env::var_os(auth::RUN_MARKER).map(|run| run.to_string_lossy().into_owned());
        let token = sign_in_token(paths, run.as_deref())?;
        OwnerClient::connect_with_token(paths, client, defaults, &token)
    }

    /// Connects and initializes with `token`, which the caller read. [`OwnerClient::connect_as`] picks the token from
    /// who is asking; this is for a caller that has one already.
    pub fn connect_with_token(
        paths: &DaemonPaths,
        client: &str,
        defaults: bool,
        token: &str,
    ) -> Result<OwnerClient, ClientError> {
        let stream = open_stream(paths).map_err(|source| ClientError::Io {
            context: format!("connecting to {}", paths.socket.display()),
            source,
        })?;
        OwnerClient::connect_over(stream, client, defaults, token)
    }

    /// Initializes over `stream`, which reaches the daemon some other way than its socket here ([`crate::wsl`]).
    pub fn connect_over(
        stream: UnixStream,
        client: &str,
        defaults: bool,
        token: &str,
    ) -> Result<OwnerClient, ClientError> {
        let io_error = |context: String| move |source| ClientError::Io { context, source };
        let reader = stream
            .try_clone()
            .map_err(io_error("setting up the connection".to_string()))?;
        let mut connected = OwnerClient {
            writer: stream,
            reader: BufReader::new(reader),
            next_id: 1,
            partial: String::new(),
            waiting: VecDeque::new(),
            actor: Actor {
                kind: ActorKind::Person,
                run: None,
                phase: None,
            },
        };
        let initialized: OwnerInitializeResult = connected.call(
            "initialize",
            &OwnerInitializeParams {
                protocol: OWNER_PROTOCOL,
                token: Some(token.trim().to_string()),
                client: Some(client.to_string()),
                defaults,
            },
            Some(Duration::from_secs(10)),
        )?;
        connected.actor = initialized.actor;
        Ok(connected)
    }

    /// Who the daemon took this connection for: a person, or the agent of a run (a connection that signed in with a
    /// run's token).
    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    /// Ends the connection from this side, as a window that was closed does. A call after it fails; connect again for
    /// another. A connection that is already closed is no error.
    pub fn close(&mut self) {
        let _ = self.writer.shutdown(std::net::Shutdown::Both);
    }

    /// Whether the daemon has closed the connection, asked of the socket without waiting. A socket that cannot be asked
    /// is taken to be closed. Bytes waiting on it are not read or lost.
    pub fn is_closed(&mut self) -> bool {
        if self.reader.get_ref().set_nonblocking(true).is_err() {
            return true;
        }
        let ended = match self.reader.fill_buf() {
            // The end of the stream is nothing to read. Bytes that are waiting mean it is open, and stay unread.
            Ok(bytes) => bytes.is_empty(),
            Err(e) => !would_wait(&e),
        };
        ended || self.reader.get_ref().set_nonblocking(false).is_err()
    }

    /// How long [`OwnerClient::next_notice`] waits for a notice (`None` waits for as long as it takes). Set it once,
    /// right after the answer to `daemon.subscribe`. On macOS a socket option cannot be set after the daemon has shut
    /// the stream down, so the error is the client's to ignore: it then reads the notices that were sent and the end of
    /// the stream, which it needs to do anyway.
    pub fn set_read_wait(&self, wait: Option<Duration>) -> io::Result<()> {
        self.reader.get_ref().set_read_timeout(wait)
    }

    /// The next notice the daemon sends unasked, for a client that subscribed. A notice whose first half arrived before
    /// the wait ran out is kept and finished by the next read.
    pub fn next_notice(&mut self) -> Result<Incoming, ClientError> {
        if let Some(notice) = self.waiting.pop_front() {
            return Ok(Incoming::Notice(notice));
        }
        match read_message(&mut self.reader, &mut self.partial) {
            Ok(Some(line)) => serde_json::from_str::<Notification>(&line)
                .map(Incoming::Notice)
                .map_err(|e| ClientError::Protocol(format!("a notice: {e}"))),
            Ok(None) => Ok(Incoming::Closed),
            Err(ClientError::Io { source, .. }) if would_wait(&source) => Ok(Incoming::Quiet),
            Err(error) => Err(error),
        }
    }

    /// Parts the connection into a half that sends and a half that receives, so a request need not wait for the
    /// notices to stop. Notices that already came are the receiver's first.
    pub fn split(self) -> (OwnerSender, OwnerReceiver) {
        // On macOS this fails once the daemon has shut the stream down; the reader then finds its end anyway.
        let _ = self.reader.get_ref().set_read_timeout(None);
        (
            OwnerSender {
                writer: self.writer,
                next_id: self.next_id,
            },
            OwnerReceiver {
                reader: self.reader,
                partial: self.partial,
                waiting: self.waiting,
            },
        )
    }

    /// One call: sends the request and reads its answer, waiting up to `wait` for it (`None` waits for as long as the
    /// daemon takes, which a stop with a long grace period needs).
    pub fn call<P: Serialize, R: DeserializeOwned>(
        &mut self,
        method: &str,
        params: &P,
        wait: Option<Duration>,
    ) -> Result<R, ClientError> {
        let io_error = |context: &'static str| {
            move |source| ClientError::Io {
                context: context.to_string(),
                source,
            }
        };
        let id = self.next_id;
        self.next_id += 1;
        self.writer
            .set_read_timeout(wait)
            .map_err(io_error("setting the wait"))?;
        send_request(&mut self.writer, id, method, params)?;
        let line = loop {
            // The first half of a notice may be there already ([`OwnerClient::next_notice`]).
            let mut line = std::mem::take(&mut self.partial);
            // One more byte than the limit, so a line over it is seen.
            let read = (&mut self.reader)
                .take(MAX_MESSAGE_BYTES as u64 + 1)
                .read_line(&mut line)
                .map_err(io_error("waiting for the daemon's answer"))?;
            if read == 0 {
                return Err(ClientError::Protocol(
                    "the daemon closed the connection without answering".to_string(),
                ));
            }
            // A notice that came before the answer is kept for whoever reads the notices.
            match serde_json::from_str::<Notification>(&line) {
                Ok(notice) => self.waiting.push_back(notice),
                Err(_) => break line,
            }
        };
        match serde_json::from_str::<Response>(&line)
            .map_err(|e| ClientError::Protocol(e.to_string()))?
        {
            Response::Success { result, .. } => serde_json::from_value(result)
                .map_err(|e| ClientError::Protocol(format!("the result: {e}"))),
            Response::Failure { error, .. } => Err(ClientError::Rpc(error)),
        }
    }
}

fn send_request<P: Serialize>(
    writer: &mut UnixStream,
    id: i64,
    method: &str,
    params: &P,
) -> Result<(), ClientError> {
    let request = Request {
        jsonrpc: JsonRpc2,
        id: RequestId::Number(id),
        method: method.to_string(),
        params: serde_json::to_value(params)
            .map_err(|e| ClientError::Protocol(format!("the params: {e}")))?,
    };
    writer
        .write_all(encode_line(&request).as_bytes())
        .map_err(|source| ClientError::Io {
            context: "sending the request".to_string(),
            source,
        })
}

/// The next whole line, or `None` at the end of the stream. A line whose first half came before a wait ran out stays
/// in `partial` for the next read.
fn read_message(
    reader: &mut BufReader<UnixStream>,
    partial: &mut String,
) -> Result<Option<String>, ClientError> {
    // One more byte than the limit, so a line over it is seen.
    match reader.take(MAX_MESSAGE_BYTES as u64 + 1).read_line(partial) {
        Ok(0) => Ok(None),
        Ok(_) if partial.ends_with('\n') => Ok(Some(std::mem::take(partial))),
        Ok(_) if partial.len() > MAX_MESSAGE_BYTES => Err(ClientError::Protocol(
            "a notice is over the size limit".to_string(),
        )),
        // The stream ended in the middle of a line.
        Ok(_) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::ConnectionReset => Ok(None),
        Err(source) => Err(ClientError::Io {
            context: "reading a notice from the daemon".to_string(),
            source,
        }),
    }
}

/// The stream to the daemon: its socket, or, for a run whose sandbox refuses every socket, the run's temp folder
/// (`crate::run_mailbox`; Linux).
fn open_stream(paths: &DaemonPaths) -> io::Result<UnixStream> {
    let stream = UnixStream::connect(&paths.socket);
    #[cfg(target_os = "linux")]
    if let Err(refused) = &stream
        && crate::run_mailbox::is_needed(refused)
        && let Some(run) = std::env::var_os(auth::RUN_MARKER)
    {
        return crate::run_mailbox::call(&paths.runs_dir, &run.to_string_lossy());
    }
    stream
}

/// The token a command signs in with. Outside a run it is the owner's token file. Inside a run (`run` is its
/// `COLLIDE_RUN`) it is that run's own, `<runs>/<run>/token`: the owner's file is not read while the run's own file
/// is there, and the run's sandbox denies it on purpose. A run with no token file (its phase is over, or the process
/// only has the marker from its tree) signs in as a person does, and when that fails too it says the run's token is
/// missing. `run` is text the run controls, so it is checked before a path is made from it.
pub fn sign_in_token(paths: &DaemonPaths, run: Option<&str>) -> Result<String, ClientError> {
    let Some(run) = run else {
        return read_owner_token(paths);
    };
    let file = run_token::token_path(&paths.runs_dir, run).ok_or_else(|| ClientError::Io {
        context: "reading the run's token".to_string(),
        source: io::Error::other(format!("COLLIDE_RUN is not a run id: {run:?}")),
    })?;
    let missing = matches!(
        std::fs::symlink_metadata(&file),
        Err(error) if error.kind() == io::ErrorKind::NotFound
    );
    if missing {
        return read_owner_token(paths).map_err(|_| ClientError::Io {
            context: format!("reading the token of run {run}"),
            source: io::Error::other(format!("the run has no token file {}", file.display())),
        });
    }
    auth::read_token_file(&file).map_err(|error| ClientError::Io {
        context: format!("reading the token of run {run}"),
        source: io::Error::other(error.to_string()),
    })
}

fn read_owner_token(paths: &DaemonPaths) -> Result<String, ClientError> {
    auth::read_token_file(&paths.token_file).map_err(|error| ClientError::Io {
        context: "reading the token file".to_string(),
        source: io::Error::other(error.to_string()),
    })
}

/// A read that found nothing yet, because its wait ran out.
fn would_wait(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}
