//! The window's terminals over a scripted daemon (ts-0408-gp): a connection per terminal, output while a call waits,
//! and what closes one. The real daemon and shim are `host/tests/phases.rs`.

mod common;

use collide_app::shell::{ChannelWindow, RecordingOpener, Shell, ShellHandle, SocketLink};
use collide_app::terminals::Terminals;
use collide_app::ui_tools_manifest;
use collide_core::owner::code;
use collide_host::clock::SystemClocks;
use collide_host::secret_store::MemorySecretStore;
use collide_host::ui_tools::{SecretStoreTokens, UiToolsEndpoint};
use common::{AlreadyThere, Channel, FakeDaemon, TempRoot, TestClocks, access, wait_until};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(20);

fn shell(root: &TempRoot, channel: &Channel) -> ShellHandle {
    let access = access(root, AlreadyThere, &TestClocks::default());
    let channel = Arc::new(channel.clone());
    ShellHandle::spawn(move || {
        let tokens = SecretStoreTokens::new(
            Arc::new(MemorySecretStore::default()),
            Arc::new(|line| eprintln!("{line}")),
        );
        let endpoint = UiToolsEndpoint::new(
            0,
            ui_tools_manifest(),
            Box::new(tokens),
            Box::new(ChannelWindow::new(channel.clone())),
            Box::new(SystemClocks),
        )
        .expect("the embedded manifest is valid");
        Shell::new(
            endpoint,
            Box::new(SocketLink::new(Arc::clone(&access))),
            Box::new(RecordingOpener::default()),
        )
        .with_terminals(Terminals::new(access, channel))
    })
}

/// Opens `t-<connection>`, and answers a key with its echo first.
fn echoing(root: &TempRoot) -> FakeDaemon {
    FakeDaemon::start(root, |conn| {
        conn.initialize();
        while let Some(request) = conn.read() {
            let name = format!("t-{}", conn.index);
            if request.method == "run.take_over" {
                conn.answer(
                    &request,
                    json!({"terminal": name, "session_id": "s", "replay": "cg=="}),
                );
            } else {
                conn.send(json!({"jsonrpc": "2.0", "method": "run.terminal_output",
                    "params": {"terminal": name, "data": request.params["data"]}}));
                conn.answer(&request, json!({}));
            }
        }
    })
}

fn take_over() -> Option<Value> {
    Some(json!({"run": "r", "phase": "p", "cols": 80, "rows": 24}))
}

fn key(terminal: &str) -> Option<Value> {
    Some(json!({"terminal": terminal, "data": "aA=="}))
}

fn call(shell: &ShellHandle, method: &str, params: Option<Value>) -> Result<Value, i64> {
    shell
        .rpc(method.to_string(), params)
        .map_err(|error| error.code)
}

#[test]
fn keys_are_answered_and_their_echo_reaches_the_window_until_the_view_is_detached() {
    let (root, channel) = (TempRoot::new(), Channel::default());
    let fake = echoing(&root);
    let shell = shell(&root, &channel);
    let opened = call(&shell, "run.take_over", take_over()).unwrap();
    assert_eq!(opened["terminal"], "t-0");
    for _ in 0..3 {
        assert_eq!(
            call(&shell, "run.terminal_input", key("t-0")),
            Ok(json!({}))
        );
    }
    let echoes: Vec<_> = channel.events().into_iter().map(|e| e.method).collect();
    assert_eq!(echoes, ["run.terminal_output"; 3]);

    let name = Some(json!({"terminal": "t-0"}));
    assert_eq!(call(&shell, "run.detach", name.clone()), Ok(json!({})));
    wait_until("the terminal's connection is closed", WAIT, || {
        fake.finished.load(std::sync::atomic::Ordering::SeqCst) == 1
    });
    assert_eq!(
        call(&shell, "run.terminal_input", key("t-0")),
        Err(code::NOT_FOUND)
    );
    assert_eq!(call(&shell, "run.detach", name), Err(code::NOT_FOUND));
}

#[test]
fn a_window_that_goes_closes_its_terminals() {
    let (root, channel) = (TempRoot::new(), Channel::default());
    let fake = echoing(&root);
    let shell = shell(&root, &channel);
    call(&shell, "run.take_over", take_over()).unwrap();
    shell.window_gone();
    wait_until("the terminal's connection is closed", WAIT, || {
        fake.finished.load(std::sync::atomic::Ordering::SeqCst) == 1
    });
}

#[test]
fn a_key_that_waits_when_the_daemon_goes_is_told_so() {
    let (root, channel) = (TempRoot::new(), Channel::default());
    let _fake = FakeDaemon::start(&root, |conn| {
        conn.initialize();
        let opened = conn.read().unwrap();
        conn.answer(
            &opened,
            json!({"terminal": "t", "session_id": "s", "replay": ""}),
        );
        conn.read();
    });
    let shell = shell(&root, &channel);
    call(&shell, "run.take_over", take_over()).unwrap();
    assert_eq!(
        call(&shell, "run.terminal_input", key("t")),
        Err(code::UNAVAILABLE)
    );
}
