//! The window's terminals (0.2; 0.11): each open one has a connection to the daemon of its own. The daemon ties a view
//! to the connection that opened it, so closing that connection closes the view and the session goes on in its shim.
//! One thread per terminal reads its connection: output goes to the event channel, and each answer goes to the call
//! that waits for it, so keys never wait behind output.

use crate::shell::{CALL_WAIT, ChannelEvent, DaemonAccess, EventChannel, dropped, unavailable};
use collide_core::owner::{Request, RequestId, Response, RpcError, RunTakeOverResult, code};
use collide_host::owner_client::{ClientError, OwnerMessage, OwnerReceiver, OwnerSender};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

type Answer = Result<Value, RpcError>;
/// The calls sent on one connection and not answered yet, by request id. `None` once the connection has ended.
type Unanswered = Arc<Mutex<Option<HashMap<i64, mpsc::Sender<Answer>>>>>;

struct Link {
    sender: OwnerSender,
    unanswered: Unanswered,
}

/// The open terminals of the window, by the name the daemon gave each.
pub struct Terminals {
    access: Arc<DaemonAccess>,
    channel: Arc<dyn EventChannel>,
    /// Whether the window started with defaults; the daemon then refuses to open one.
    defaults: bool,
    open: BTreeMap<String, Link>,
}

impl Terminals {
    pub fn new(access: Arc<DaemonAccess>, channel: Arc<dyn EventChannel>) -> Self {
        Terminals {
            access,
            channel,
            defaults: false,
            open: BTreeMap::new(),
        }
    }

    pub(crate) fn set_defaults(&mut self, defaults: bool) {
        self.defaults = defaults;
    }

    /// Closes every view: the window's page is gone.
    pub(crate) fn close_all(&mut self) {
        self.open.clear();
    }

    /// `run.take_over`: opens the terminal on a new connection. Output that comes after the answer's replay may reach
    /// the window before the answer does, so the page keeps output of a terminal it does not know yet.
    pub(crate) fn open(&mut self, request: &Request) -> Answer {
        self.open.retain(|_, link| {
            link.unanswered
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
        });
        let mut client = self.access.connect_as(self.defaults)?;
        let opened: RunTakeOverResult =
            match client.call(&request.method, &request.params, Some(CALL_WAIT)) {
                Ok(opened) => opened,
                Err(ClientError::Rpc(error)) => return Err(error),
                Err(error) => return Err(dropped(&request.method, &error, CALL_WAIT)),
            };
        let (sender, receiver) = client.split();
        let unanswered: Unanswered = Arc::new(Mutex::new(Some(HashMap::new())));
        let (answers, channel) = (Arc::clone(&unanswered), Arc::clone(&self.channel));
        thread::Builder::new()
            .name("collide-terminal".into())
            .spawn(move || relay(receiver, &answers, channel.as_ref()))
            .map_err(|error| {
                unavailable(format!("could not start the terminal's reader: {error}"))
            })?;
        self.open
            .insert(opened.terminal.clone(), Link { sender, unanswered });
        Ok(serde_json::to_value(opened).expect("a RunTakeOverResult is JSON"))
    }

    /// A call on an open terminal, sent on its own connection. Its answer comes on the receiver.
    pub(crate) fn send(&mut self, request: &Request) -> Result<mpsc::Receiver<Answer>, RpcError> {
        let name = request.params["terminal"].as_str().unwrap_or_default();
        let Some(link) = self.open.get_mut(name) else {
            return Err(not_open(name));
        };
        let (reply, answer) = mpsc::channel();
        match link
            .unanswered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            Some(calls) => calls.insert(link.sender.next_id(), reply),
            None => return Err(ended()),
        };
        link.sender
            .send(&request.method, &request.params)
            .map_err(|error| dropped(&request.method, &error, CALL_WAIT))?;
        Ok(answer)
    }

    /// `run.detach`: ends the terminal's connection, which is what closes its view in the daemon.
    pub(crate) fn detach(&mut self, request: &Request) -> Answer {
        let name = request.params["terminal"].as_str().unwrap_or_default();
        match self.open.remove(name) {
            Some(_) => Ok(serde_json::json!({})),
            None => Err(not_open(name)),
        }
    }
}

fn not_open(name: &str) -> RpcError {
    RpcError::new(
        code::NOT_FOUND,
        format!("no terminal `{name}` is open in this window"),
    )
}

fn ended() -> RpcError {
    unavailable("the terminal's connection to the daemon has ended".to_string())
}

fn relay(mut receiver: OwnerReceiver, unanswered: &Unanswered, channel: &dyn EventChannel) {
    loop {
        match receiver.next_message() {
            Ok(Some(OwnerMessage::Notice(notice))) => channel.emit(&ChannelEvent::from(notice)),
            Ok(Some(OwnerMessage::Answer(answer))) => settle(unanswered, answer),
            Ok(None) => break,
            Err(error) => {
                eprintln!("collide: a terminal's connection: {error}");
                break;
            }
        }
    }
    let left = unanswered.lock().unwrap_or_else(|e| e.into_inner()).take();
    for reply in left.into_iter().flat_map(HashMap::into_values) {
        let _ = reply.send(Err(ended()));
    }
}

fn settle(unanswered: &Unanswered, answer: Response) {
    let (id, result) = match answer {
        Response::Success { id, result, .. } => (Some(id), Ok(result)),
        Response::Failure { id, error, .. } => (id, Err(error)),
    };
    let Some(RequestId::Number(id)) = id else {
        return;
    };
    let waiting = unanswered
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
        .and_then(|calls| calls.remove(&id));
    if let Some(reply) = waiting {
        let _ = reply.send(result);
    }
}
