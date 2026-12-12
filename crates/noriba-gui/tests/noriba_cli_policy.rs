//! #357 Task 27c: every `noriba-cli` messaging command shows the passcode policy error exactly, and none retries it
//! (spec 5.8): the real `noriba-cli` binary against an in-process `IpcServer` on a unique endpoint that answers with
//! `POLICY_CLI_ERROR`. Only "messaging is starting" is resent; a policy error is the user's to fix in the project
//! settings, so resending would only hide it. Nothing here touches user data; the GUI `noriba` is not launched.

use std::process::{Command, Output, Stdio};
use std::time::Duration;

use noriba_config::passcode_policy::POLICY_CLI_ERROR;
use noriba_gui::viewer::ipc::IpcServer;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

fn unique_server() -> IpcServer {
    let key = format!("pol{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let name = noriba_viewer::protocol::ipc_endpoint_name(&key, std::process::id());
    let ep = if cfg!(windows) {
        name
    } else {
        std::env::temp_dir().join(name).display().to_string()
    };
    IpcServer::start(ep).unwrap()
}

/// Runs `noriba-cli <args>` against `server`, answers its first request with the policy error and returns the
/// request and the finished process.
fn run_refused(server: &IpcServer, args: &[&str]) -> (IpcRequest, Output) {
    let child = Command::new(env!("CARGO_BIN_EXE_noriba-cli"))
        .env_remove("WSL_DISTRO_NAME")
        .env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut request = None;
    for _ in 0..500 {
        if let Some(p) = server.try_recv() {
            request = Some(p.request.clone());
            p.reply(IpcResponse::err(POLICY_CLI_ERROR));
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    (request.expect("the cli never asked"), out)
}

/// The request a command line must produce.
type Expect = fn(&IpcRequest) -> bool;

#[test]
fn every_messaging_command_prints_the_policy_error_exactly_and_does_not_retry() {
    let commands: [(&[&str], Expect); 5] = [
        (&["msg", "list"], |r| {
            matches!(r, IpcRequest::MsgList { .. })
        }),
        (&["msg", "send", "--role", "dev", "hello"], |r| {
            matches!(r, IpcRequest::MsgSend { .. })
        }),
        (&["msg", "status"], |r| {
            matches!(r, IpcRequest::MsgStatus { .. })
        }),
        (&["msg", "join", "--role", "dev"], |r| {
            matches!(r, IpcRequest::MsgJoin { .. })
        }),
        (&["terminal", "open", "--role", "dev"], |r| {
            matches!(r, IpcRequest::TerminalOpen { .. })
        }),
    ];
    for (args, is_expected) in commands {
        let server = unique_server();
        let (request, out) = run_refused(&server, args);
        assert!(is_expected(&request), "{args:?}: {request:?}");
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!("noriba-cli: {POLICY_CLI_ERROR}\n"),
            "{args:?}"
        );
        assert!(
            String::from_utf8_lossy(&out.stdout).is_empty(),
            "{args:?}: {out:?}"
        );
        // A retry would have come within its 100 ms resend pause, before the process ended.
        std::thread::sleep(Duration::from_millis(300));
        assert!(server.try_recv().is_none(), "{args:?} must not be resent");
    }
}

#[test]
fn msg_leave_is_not_refused_by_the_cli_and_prints_nothing_extra() {
    // `msg leave` is answered ok by noriba without a host; the CLI adds nothing and exits 0.
    let server = unique_server();
    let child = Command::new(env!("CARGO_BIN_EXE_noriba-cli"))
        .env_remove("WSL_DISTRO_NAME")
        .env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint())
        .args(["msg", "leave"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..500 {
        if let Some(p) = server.try_recv() {
            assert!(matches!(p.request, IpcRequest::MsgLeave { .. }));
            p.reply(IpcResponse::ok());
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
}
