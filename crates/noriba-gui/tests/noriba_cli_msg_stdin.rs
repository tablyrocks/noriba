//! `noriba-cli msg send` against stdin pipes (#294). The real `noriba-cli`
//! binary runs against an in-process `IpcServer` on a unique endpoint; it
//! touches no user data. The GUI `noriba` is never launched.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use noriba_gui::viewer::ipc::IpcServer;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

fn unique_server() -> IpcServer {
    let key = format!("cli{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let name = noriba_viewer::protocol::ipc_endpoint_name(&key, std::process::id());
    let ep = if cfg!(windows) {
        name
    } else {
        std::env::temp_dir().join(name).display().to_string()
    };
    IpcServer::start(ep).unwrap()
}

fn cli_in(server: &IpcServer) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_noriba-cli"));
    c.env_remove("WSL_DISTRO_NAME")
        .env_remove("NORIBA_CLI_STDIN_TTY")
        .env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

fn answer(server: &IpcServer, r: IpcResponse) -> IpcRequest {
    for _ in 0..500 {
        if let Some(p) = server.try_recv() {
            let q = p.request.clone();
            p.reply(r);
            return q;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("cli never asked");
}

/// Kills the child when a failed assertion unwinds, so no test leaves a
/// `noriba-cli` behind.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
    /// The exit code, or a panic when the child is still running at `limit`.
    fn exit_within(&mut self, limit: Duration) -> Option<i32> {
        let started = Instant::now();
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status.code();
            }
            assert!(started.elapsed() < limit, "noriba-cli is still running");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn stderr(&mut self) -> String {
        let mut text = String::new();
        let _ = self.0.stderr.take().unwrap().read_to_string(&mut text);
        text
    }
}

/// Shorter than the 5 s stdin wait: a command that ends within it did not
/// wait for stdin.
const PROMPT: Duration = Duration::from_secs(4);

#[test]
fn an_open_pipe_without_a_message_gives_up_after_five_seconds() {
    let server = unique_server();
    let started = Instant::now();
    // The forgotten-target form: "hello" is parsed as the target <ID>.
    let mut child = Running(
        cli_in(&server)
            .args(["msg", "send", "hello"])
            .spawn()
            .unwrap(),
    );
    // Hold the write end open and never write: no data, no EOF.
    let held = child.0.stdin.take().unwrap();
    assert_eq!(child.exit_within(Duration::from_secs(20)), Some(2));
    assert!(
        started.elapsed() >= Duration::from_secs(4),
        "it did not wait"
    );
    let err = child.stderr();
    assert!(
        err.contains("no message arrived on stdin within 5 s (target: <ID> \"hello\")"),
        "{err}"
    );
    assert!(err.contains("pass - as <MSG>"), "{err}");
    assert!(server.try_recv().is_none(), "nothing may be sent");
    drop(held);
}

#[test]
fn a_message_argument_never_waits_for_an_open_pipe() {
    let server = unique_server();
    let started = Instant::now();
    let mut child = Running(
        cli_in(&server)
            .args(["msg", "send", "--role", "mac", "hello"])
            .spawn()
            .unwrap(),
    );
    let held = child.0.stdin.take().unwrap();
    let req = answer(&server, IpcResponse::ok());
    assert!(
        matches!(&req, IpcRequest::MsgSend { message, .. } if message == "hello"),
        "{req:?}"
    );
    assert_eq!(child.exit_within(PROMPT), Some(0));
    assert!(started.elapsed() < PROMPT, "it waited for stdin");
    drop(held);
}

fn send_piped(args: &[&str], input: &str) -> IpcRequest {
    let server = unique_server();
    let mut child = Running(cli_in(&server).args(args).spawn().unwrap());
    let mut stdin = child.0.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let req = answer(&server, IpcResponse::ok());
    assert_eq!(child.exit_within(PROMPT), Some(0));
    req
}

#[test]
fn a_piped_message_is_sent_without_its_trailing_newline() {
    let req = send_piped(&["msg", "send", "--role", "mac"], "line1\nline2\n");
    assert!(
        matches!(&req, IpcRequest::MsgSend { message, target_role: Some(role), .. }
            if message == "line1\nline2" && role == "mac"),
        "{req:?}"
    );
}

#[test]
fn a_dash_message_is_read_from_the_pipe() {
    let req = send_piped(&["msg", "send", "--role", "mac", "-"], "hello\n");
    assert!(
        matches!(&req, IpcRequest::MsgSend { message, .. } if message == "hello"),
        "{req:?}"
    );
}

#[test]
fn an_empty_pipe_is_refused_at_once() {
    let server = unique_server();
    let mut child = Running(
        cli_in(&server)
            .args(["msg", "send", "--role", "mac"])
            .spawn()
            .unwrap(),
    );
    drop(child.0.stdin.take());
    assert_eq!(child.exit_within(PROMPT), Some(2));
    let err = child.stderr();
    assert!(err.contains("the message is empty"), "{err}");
    assert!(server.try_recv().is_none());
}

#[test]
fn msg_list_ignores_an_open_pipe() {
    // Issue #294 item 3: the chained `msg list; msg send` has no other wait.
    let server = unique_server();
    let started = Instant::now();
    let mut child = Running(cli_in(&server).args(["msg", "list"]).spawn().unwrap());
    let held = child.0.stdin.take().unwrap();
    let req = answer(&server, IpcResponse::ok());
    assert!(matches!(req, IpcRequest::MsgList { .. }), "{req:?}");
    assert_eq!(child.exit_within(PROMPT), Some(0));
    assert!(started.elapsed() < PROMPT, "it waited for stdin");
    drop(held);
}

/// #442: the WSL script starts the exe with stdin from /dev/null when the
/// caller's stdin is a terminal and says so in NORIBA_CLI_STDIN_TTY.
fn cli_behind_the_wsl_script_on_a_terminal(server: &IpcServer) -> Command {
    let mut c = cli_in(server);
    c.env("NORIBA_CLI_STDIN_TTY", "1").stdin(Stdio::null());
    c
}

#[test]
fn a_terminal_stdin_replaced_by_the_wsl_script_still_asks_for_the_message() {
    let server = unique_server();
    let mut child = Running(
        cli_behind_the_wsl_script_on_a_terminal(&server)
            .args(["msg", "send", "--role", "mac"])
            .spawn()
            .unwrap(),
    );
    assert_eq!(child.exit_within(PROMPT), Some(2));
    let err = child.stderr();
    assert!(
        err.contains("missing message text (give it as an argument or pipe it on stdin)"),
        "{err}"
    );
    assert!(server.try_recv().is_none(), "nothing may be sent");
}

#[test]
fn a_terminal_stdin_replaced_by_the_wsl_script_still_asks_for_the_list_rows() {
    let server = unique_server();
    let mut child = Running(
        cli_behind_the_wsl_script_on_a_terminal(&server)
            .args(["list", "set"])
            .spawn()
            .unwrap(),
    );
    assert_eq!(child.exit_within(PROMPT), Some(2));
    let err = child.stderr();
    assert!(err.contains("pipe the rows on stdin"), "{err}");
    assert!(server.try_recv().is_none(), "nothing may be sent");
}

#[test]
fn a_message_argument_is_sent_behind_the_wsl_script_on_a_terminal() {
    let server = unique_server();
    let mut child = Running(
        cli_behind_the_wsl_script_on_a_terminal(&server)
            .args(["msg", "send", "--role", "mac", "hello"])
            .spawn()
            .unwrap(),
    );
    let req = answer(&server, IpcResponse::ok());
    assert!(
        matches!(&req, IpcRequest::MsgSend { message, .. } if message == "hello"),
        "{req:?}"
    );
    assert_eq!(child.exit_within(PROMPT), Some(0));
}
