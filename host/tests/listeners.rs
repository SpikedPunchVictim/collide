//! The listener check (ts-0208-dx; 0.3, An ACP agent's listener): the parse of what `lsof` prints, and one real
//! `lsof` against a listener the test opens itself on 127.0.0.1. The process the real `lsof` is asked about is the
//! test's own, or a child it starts with an environment of its own and reaps: no test touches a process it did not
//! start, a real agent, or the network beyond a loopback socket that nothing connects to.

use collide_host::listeners::{Listener, ListenerCheck, lsof_listeners, parse_lsof};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::time::Duration;

fn listener(address: &str, port: u16) -> Listener {
    Listener {
        address: address.to_string(),
        port,
    }
}

// ---- the parse ---------------------------------------------------------------------------------------------------

/// What `lsof -a -p <pid> -iTCP -sTCP:LISTEN -nP` prints on macOS: a header and a line for each socket.
const PRINTED: &str = "\
COMMAND     PID USER   FD   TYPE             DEVICE SIZE/OFF NODE NAME
python3   53514   me    3u  IPv4 0x1c2d3e4f5a6b7c8d      0t0  TCP 127.0.0.1:52211 (LISTEN)
node      53514   me   20u  IPv6 0x1c2d3e4f5a6b7c8e      0t0  TCP *:4096 (LISTEN)
node      53514   me   21u  IPv6 0x1c2d3e4f5a6b7c8f      0t0  TCP [::1]:4097 (LISTEN)
node      53514   me   22u  IPv4 0x1c2d3e4f5a6b7c90      0t0  TCP *:4096 (LISTEN)
";

#[test]
fn each_listening_socket_is_an_address_and_a_port_with_a_repeat_once_and_in_order() {
    assert_eq!(
        parse_lsof(PRINTED),
        vec![
            listener("*", 4096),
            listener("127.0.0.1", 52211),
            listener("::1", 4097),
        ]
    );
}

#[test]
fn nothing_printed_is_no_listener() {
    assert_eq!(parse_lsof(""), Vec::<Listener>::new());
    assert_eq!(
        parse_lsof("COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\n"),
        Vec::<Listener>::new()
    );
}

#[test]
fn a_line_that_is_not_a_listening_socket_is_ignored() {
    let printed = "\
COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME
node 1 me 20u IPv4 0x1 0t0 TCP 127.0.0.1:50000->127.0.0.1:4096 (ESTABLISHED)
node 1 me 21u IPv4 0x2 0t0 TCP 127.0.0.1:4100 (LISTEN)
lsof: WARNING: something it printed on stdout
node 1 me 22u IPv4 0x3 0t0 TCP 127.0.0.1:notaport (LISTEN)
node 1 me 23u IPv4 0x4 0t0 TCP 127.0.0.1:99999 (LISTEN)
";
    assert_eq!(parse_lsof(printed), vec![listener("127.0.0.1", 4100)]);
}

// ---- the real lsof -----------------------------------------------------------------------------------------------

#[test]
#[cfg_attr(windows, ignore = "there is no lsof on Windows")]
fn the_real_lsof_reports_the_loopback_port_a_process_listens_on() {
    let socket = TcpListener::bind("127.0.0.1:0").expect("a loopback socket");
    let port = socket.local_addr().unwrap().port();
    let found = lsof_listeners(std::process::id()).expect("lsof runs");
    assert!(
        found.contains(&listener("127.0.0.1", port)),
        "{port} is not in {found:?}"
    );
    drop(socket);
}

#[test]
#[cfg_attr(windows, ignore = "there is no lsof on Windows")]
fn the_real_lsof_reports_none_for_a_process_that_listens_on_nothing() {
    let mut child = Command::new("/bin/sleep")
        .arg("30")
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("sleep starts");
    let found = lsof_listeners(child.id());
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(found, Ok(Vec::new()));
}

#[test]
fn the_system_check_runs_the_real_lsof_after_a_few_seconds() {
    let check = ListenerCheck::system();
    assert_eq!(check.first_after, Duration::from_secs(3));
    let socket = TcpListener::bind("127.0.0.1:0").expect("a loopback socket");
    let port = socket.local_addr().unwrap().port();
    let found = (check.source)(std::process::id()).expect("lsof runs");
    assert!(found.contains(&listener("127.0.0.1", port)));
}
