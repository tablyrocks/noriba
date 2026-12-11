//! `noriba-cli demo sdd` against the real binary (#370, Task 13). The binary
//! runs against an in-process `IpcServer` on a unique endpoint, with a private
//! temp directory; it touches no user data and the GUI `noriba` is never
//! launched. The entry's own child `noriba-cli` calls (`msg status`,
//! `terminal open`) come back to the same server through the inherited
//! environment, which also covers `ProcessRunner`'s spawn, environment and
//! exit-code path against the real binary.

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use noriba_gui::viewer::ipc::IpcServer;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

/// A terminal ID: the entry refuses a caller that is not one.
const CALLER: &str = "44444444-4444-4444-8444-444444444444";
const TARGET: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";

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

/// The CLI in a private temp directory (`temp_dir()` of the child), so the
/// run directory the entry makes is found, and removed, there.
fn cli_in(server: &IpcServer, temp: &std::path::Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_noriba-cli"));
    c.env_remove("WSL_DISTRO_NAME")
        .env("NORIBA_TERMINAL_ID", CALLER)
        .env("NORIBA_IPC", server.endpoint())
        .env("TMP", temp)
        .env("TEMP", temp)
        .env("TMPDIR", temp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

fn answer(server: &IpcServer, r: IpcResponse) -> IpcRequest {
    for _ in 0..1000 {
        if let Some(p) = server.try_recv() {
            let q = p.request.clone();
            p.reply(r);
            return q;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("cli never asked");
}

/// Kills the child when a failed assertion unwinds.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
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

const LIMIT: Duration = Duration::from_secs(20);

fn entries(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir).unwrap().count()
}

#[test]
fn messaging_not_ready_exits_two_with_noribas_text_and_the_hint_and_opens_nothing() {
    let server = unique_server();
    let temp = tempfile::tempdir().unwrap();
    let mut child = Running(
        cli_in(&server, temp.path())
            .args(["demo", "sdd", "--check"])
            .spawn()
            .unwrap(),
    );
    let first = answer(
        &server,
        IpcResponse::err("the project has no messaging passcode"),
    );
    assert!(matches!(first, IpcRequest::MsgStatus { .. }), "{first:?}");
    assert_eq!(child.exit_within(LIMIT), Some(2));
    let err = child.stderr();
    let text = err
        .find("the project has no messaging passcode")
        .expect(&err);
    let hint = err
        .find("noriba-cli: demo sdd needs messaging for this project (fix what the message above names in the project settings)")
        .expect(&err);
    assert!(text < hint, "{err}");
    assert!(server.try_recv().is_none(), "no TerminalOpen may follow");
    assert_eq!(entries(temp.path()), 0, "no run directory was made");
}

fn open_request(check: bool) -> (IpcRequest, tempfile::TempDir) {
    let server = unique_server();
    let temp = tempfile::tempdir().unwrap();
    let mut args = vec!["demo", "sdd"];
    if check {
        args.push("--check");
    }
    let mut child = Running(cli_in(&server, temp.path()).args(&args).spawn().unwrap());
    let first = answer(&server, IpcResponse::ok());
    assert!(matches!(first, IpcRequest::MsgStatus { .. }), "{first:?}");
    // The open fails, which ends the run: exit 1 and the directory is gone.
    let open = answer(&server, IpcResponse::err("no room for another tab"));
    assert_eq!(child.exit_within(LIMIT), Some(1));
    let err = child.stderr();
    assert!(err.contains("no room for another tab"), "{err}");
    assert_eq!(entries(temp.path()), 0, "the run directory was removed");
    (open, temp)
}

#[test]
fn the_controller_tab_is_opened_with_the_fixed_command() {
    for check in [true, false] {
        let (request, temp) = open_request(check);
        let IpcRequest::TerminalOpen {
            terminal,
            shell,
            cwd,
            command,
            close_on_exit,
            role,
            background,
            ..
        } = request
        else {
            panic!("the request after msg status is not TerminalOpen");
        };
        assert_eq!(terminal, CALLER);
        assert_eq!(role.as_deref(), Some("demo-controller"));
        assert!(close_on_exit);
        assert_eq!(background, check);
        assert_eq!(
            shell.as_deref(),
            Some(if cfg!(windows) { "powershell" } else { "login" })
        );
        assert_eq!(cwd, None, "the tab never starts in the run directory");
        // The tab runs the very executable that was started, by its path.
        assert_eq!(
            std::path::Path::new(&command[0]).file_stem(),
            std::path::Path::new(env!("CARGO_BIN_EXE_noriba-cli")).file_stem(),
            "{command:?}"
        );
        assert!(
            std::path::Path::new(&command[0]).is_absolute(),
            "{command:?}"
        );
        assert_eq!(
            command[1..4],
            ["demo", "controller", "--run-dir"],
            "{command:?}"
        );
        let dir = std::path::PathBuf::from(&command[4]);
        assert!(
            dir.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("noriba-demo-"),
            "{command:?}"
        );
        // The run directory is made under the child's temp dir (TMP / TEMP / TMPDIR).
        assert_eq!(
            dir.parent().map(|p| p.canonicalize().unwrap()),
            Some(temp.path().canonicalize().unwrap()),
            "{command:?}"
        );
        assert_eq!(command[5], "--origin");
        assert_eq!(command[6], CALLER);
        assert_eq!(command[7], "--origin-pid");
        assert!(
            command[8].parse::<u32>().is_ok_and(|pid| pid > 0),
            "{command:?}"
        );
        assert_eq!(
            command.get(9).map(String::as_str),
            check.then_some("--check")
        );
        assert_eq!(command.len(), if check { 10 } else { 9 });
    }
}

#[test]
fn a_caller_that_is_not_a_terminal_id_is_a_usage_error_before_any_request() {
    let server = unique_server();
    let temp = tempfile::tempdir().unwrap();
    let mut child = Running(
        cli_in(&server, temp.path())
            .env("NORIBA_TERMINAL_ID", "tid-1")
            .args(["demo", "sdd", "--check"])
            .spawn()
            .unwrap(),
    );
    assert_eq!(child.exit_within(LIMIT), Some(2));
    assert!(child.stderr().contains("NORIBA_TERMINAL_ID"));
    assert!(server.try_recv().is_none());
    assert_eq!(entries(temp.path()), 0);
}

/// The CLI half of what `ProcessRunner` does when it sends a message: the
/// text on stdin, `-` as the message, a terminal ID as the target. (The
/// runner's own pipe is covered by `cli_ops` unit tests; the role form of
/// this is in `noriba_cli_msg_stdin`.)
#[test]
fn a_dash_message_to_a_terminal_id_is_read_from_the_pipe_and_the_exit_code_follows_the_host() {
    for (response, code) in [(IpcResponse::ok(), 0), (IpcResponse::err("no route"), 1)] {
        let server = unique_server();
        let temp = tempfile::tempdir().unwrap();
        let mut child = Running(
            cli_in(&server, temp.path())
                .args(["msg", "send", TARGET, "-"])
                .spawn()
                .unwrap(),
        );
        let mut stdin = child.0.stdin.take().unwrap();
        stdin
            .write_all(b"Status: READY_FOR_REVIEW - T (attempt 1)\n")
            .unwrap();
        drop(stdin);
        let req = answer(&server, response);
        assert!(
            matches!(&req, IpcRequest::MsgSend { target_id: Some(id), message, .. }
                if id == TARGET && message == "Status: READY_FOR_REVIEW - T (attempt 1)"),
            "{req:?}"
        );
        assert_eq!(child.exit_within(LIMIT), Some(code));
    }
}
