//! `noriba-cli msg send` outcomes end to end (#357, spec 5.3): the real `noriba-cli` binary against an in-process
//! `IpcServer` on a unique endpoint. An uncertain delivery exits 3 and a reply that never came is uncertain too,
//! and the request is never sent a second time. Nothing here touches user data; the GUI `noriba` is not launched.

use std::process::{Command, Output, Stdio};
use std::time::Duration;

use noriba_gui::viewer::ipc::IpcServer;
use noriba_viewer::protocol::{
    IpcRequest, IpcResponse, TargetOutcome, TargetState, decode_response,
};

fn cli(server: &IpcServer, args: &[&str]) -> std::process::Child {
    let mut c = Command::new(env!("CARGO_BIN_EXE_noriba-cli"));
    c.env_remove("WSL_DISTRO_NAME")
        .env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c.spawn().unwrap()
}

fn unique_server() -> IpcServer {
    let key = format!("snd{}", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let name = noriba_viewer::protocol::ipc_endpoint_name(&key, std::process::id());
    let ep = if cfg!(windows) {
        name
    } else {
        std::env::temp_dir().join(name).display().to_string()
    };
    IpcServer::start(ep).unwrap()
}

/// Takes the next request and either answers it or, with `None`, drops it unanswered.
fn take(server: &IpcServer, r: Option<IpcResponse>) -> IpcRequest {
    for _ in 0..500 {
        if let Some(p) = server.try_recv() {
            let q = p.request.clone();
            if let Some(r) = r {
                p.reply(r);
            }
            return q;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("cli never asked");
}

fn text(out: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn target(host: &str, state: TargetState) -> TargetOutcome {
    TargetOutcome {
        host: host.into(),
        state,
        reason: None,
    }
}

#[test]
fn an_uncertain_single_target_exits_three_with_the_uncertain_line() {
    let server = unique_server();
    let child = cli(&server, &["msg", "send", "--role", "worker", "hello"]);
    let error = "delivery uncertain: the connection to MAC broke while the message was being sent; it may or may not have arrived";
    take(
        &server,
        Some(IpcResponse::err(error).with_targets(vec![target("MAC", TargetState::Uncertain)])),
    );
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert_eq!(stdout, "");
    assert_eq!(stderr, format!("noriba-cli: {error}\n"));
}

#[test]
fn an_all_send_with_an_uncertain_target_prints_the_summary_and_exits_three() {
    let server = unique_server();
    let child = cli(&server, &["msg", "send", "--all", "hello"]);
    let summary = "Message delivered to 1 terminal(s); delivery uncertain for 1 terminal(s) (MAC)";
    take(
        &server,
        Some(IpcResponse::ok_with_data(summary).with_targets(vec![
            target("DANDY", TargetState::Written),
            target("MAC", TargetState::Uncertain),
        ])),
    );
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert_eq!(stdout, format!("{summary}\n"));
    assert_eq!(stderr, "");
}

#[test]
fn an_old_format_reply_prints_the_old_text_and_exits_zero() {
    let server = unique_server();
    let child = cli(&server, &["msg", "send", "--all", "hello"]);
    // The literal line an older noriba writes.
    let old =
        decode_response(r#"{"ok":true,"data":"Message delivered to 2 terminal(s)"}"#).unwrap();
    take(&server, Some(old));
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(stdout, "Message delivered to 2 terminal(s)\n");
}

#[test]
fn a_request_noriba_never_answers_is_uncertain_and_is_sent_only_once() {
    let server = unique_server();
    let child = cli(&server, &["msg", "send", "--role", "worker", "hello"]);
    // Dropped unanswered: the server's own answer is "noriba is not responding".
    let req = take(&server, None);
    assert!(matches!(req, IpcRequest::MsgSend { .. }), "{req:?}");
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = text(&out);
    assert_eq!(out.status.code(), Some(3), "{stderr}");
    assert_eq!(stdout, "");
    assert_eq!(
        stderr,
        "noriba-cli: delivery uncertain: noriba did not answer after the message was sent (noriba is not responding); it may or may not have arrived\n"
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(server.try_recv().is_none(), "the request was sent again");
}

#[test]
fn a_plain_refusal_stays_exit_one() {
    let server = unique_server();
    let child = cli(&server, &["msg", "send", "--role", "worker", "hello"]);
    take(
        &server,
        Some(IpcResponse::err(
            "failed to send message: no matching destination terminals found",
        )),
    );
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
}
