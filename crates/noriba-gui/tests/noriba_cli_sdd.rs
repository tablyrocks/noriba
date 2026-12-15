//! `noriba-cli sdd` against the real binary (#382, Task 7). The binary runs
//! against an in-process `IpcServer` on a unique endpoint, with private temp
//! directories; it touches no user data and the GUI `noriba` is never
//! launched. Every sdd command drives noriba through child `noriba-cli`
//! processes (`terminal open`, `msg send`, `list set`, ...), which reach the
//! same server through the inherited environment, so this covers the
//! `ProcessRunner` spawn, environment, stdin and exit-code path end to end.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use noriba_gui::viewer::ipc::IpcServer;
use noriba_viewer::list::ListRow;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

/// The terminal the commands run in.
const CALLER: &str = "44444444-4444-4444-8444-444444444444";
/// The tab `sdd open` is answered with.
const WORKER: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
/// A tab that noriba does not know.
const MISSING: &str = "6c1d9d9a-1f43-4b0e-9a55-0d8f3a0b1e22";
/// A terminal of another host.
const PEER: &str = "9f0c2b1e-7a3d-4e55-8b1a-2c4d6e8f0a13";

const OLD_STATUS: &str = "Status: READY_FOR_REVIEW - 1 (old round)";
const NEW_STATUS: &str = "Status: READY_FOR_REVIEW - 1 (new round)";
const PREFIX: &str = "Status: READY_FOR_REVIEW - 1";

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

/// The CLI in a private temp directory (the `temp_dir()` of the child).
fn cli_in(server: &IpcServer, temp: &Path) -> Command {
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

/// The next request, answered with `r`; waits `within` for it.
fn answer_within(server: &IpcServer, r: IpcResponse, within: Duration) -> IpcRequest {
    let started = Instant::now();
    while started.elapsed() < within {
        if let Some(p) = server.try_recv() {
            let q = p.request.clone();
            p.reply(r);
            return q;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("cli never asked");
}

fn answer(server: &IpcServer, r: IpcResponse) -> IpcRequest {
    answer_within(server, r, Duration::from_secs(10))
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

    fn still_running(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    fn stdout(&mut self) -> String {
        let mut text = String::new();
        let _ = self.0.stdout.take().unwrap().read_to_string(&mut text);
        text
    }

    fn stderr(&mut self) -> String {
        let mut text = String::new();
        let _ = self.0.stderr.take().unwrap().read_to_string(&mut text);
        text
    }
}

const LIMIT: Duration = Duration::from_secs(20);

/// A finished command: its exit code, stdout and stderr.
fn finish(mut child: Running, limit: Duration) -> (Option<i32>, String, String) {
    let code = child.exit_within(limit);
    (code, child.stdout(), child.stderr())
}

fn labels(rows: &[ListRow]) -> Vec<&str> {
    rows.iter().map(|r| r.label.as_str()).collect()
}

fn append(path: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

/// `sdd plan` with the labels on stdin; the server answers the `list set`.
fn plan(server: &IpcServer, temp: &Path, dir: &Path, stdin: &str) -> Vec<IpcRequest> {
    let mut child = Running(
        cli_in(server, temp)
            .args(["sdd", "plan", "--dir"])
            .arg(dir)
            .spawn()
            .unwrap(),
    );
    let mut pipe = child.0.stdin.take().unwrap();
    pipe.write_all(stdin.as_bytes()).unwrap();
    drop(pipe);
    let seen = vec![answer(server, IpcResponse::ok())];
    let (code, _, err) = finish(child, LIMIT);
    assert_eq!(code, Some(0), "{err}");
    seen
}

/// `sdd open` for worker-1 on item 1; answers `terminal open` with `WORKER`.
fn open_worker(
    server: &IpcServer,
    temp: &Path,
    dir: &Path,
    handoff: &Path,
    message_file: &Path,
) -> (Vec<IpcRequest>, String) {
    let child = Running(
        cli_in(server, temp)
            .args(["sdd", "open", "--dir"])
            .arg(dir)
            .args(["--role", "worker-1", "--item", "1", "--stage", "worker"])
            .arg("--handoff")
            .arg(handoff)
            .arg("--message-file")
            .arg(message_file)
            .args(["--", "agent"])
            .spawn()
            .unwrap(),
    );
    let seen = vec![
        answer(server, IpcResponse::ok_with_data(WORKER)),
        answer(server, IpcResponse::ok()),
        answer(server, IpcResponse::ok()),
    ];
    let (code, out, err) = finish(child, LIMIT);
    assert_eq!(code, Some(0), "{err}");
    (seen, out)
}

#[test]
fn plan_open_wait_and_close_run_end_to_end() {
    let server = unique_server();
    let temp = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let dir: PathBuf = work.path().to_path_buf();
    let report = dir.join("report.md");
    let message_file = dir.join("message.txt");
    let message = "Please do task one and write the report.";
    std::fs::write(&message_file, message).unwrap();
    // A status line from an earlier round, there before `sdd open` notes where
    // the handoff file stands.
    std::fs::write(&report, format!("# report\n{OLD_STATUS}\n")).unwrap();

    // 1. sdd plan: four rows, display-only.
    let seen = plan(&server, temp.path(), &dir, "Task one\nTask two\n");
    let IpcRequest::ListSet {
        terminal,
        rows,
        display_only,
        ..
    } = &seen[0]
    else {
        panic!("sdd plan sent {:?}", seen[0]);
    };
    assert_eq!(terminal, CALLER);
    assert!(display_only);
    assert_eq!(
        labels(rows),
        [
            "⬜ Task one",
            "⬜ Task two",
            "⬜ Final whole-branch review",
            "⬜ Finish"
        ]
    );

    // 2. sdd open: the tab, then the message, then the row.
    let (seen, out) = open_worker(&server, temp.path(), &dir, &report, &message_file);
    assert_eq!(out.trim(), WORKER);
    let IpcRequest::TerminalOpen {
        terminal,
        shell,
        command,
        close_on_exit,
        role,
        background,
        ..
    } = &seen[0]
    else {
        panic!("the first request of sdd open is {:?}", seen[0]);
    };
    assert_eq!(terminal, CALLER);
    assert!(background, "the worker tab opens in the background");
    assert!(!close_on_exit, "the worker tab stays after its agent exits");
    assert_eq!(*shell, None, "no shell is picked for the tab");
    assert_eq!(role.as_deref(), Some("worker-1"));
    assert_eq!(command, &["agent"]);
    assert!(
        matches!(&seen[1], IpcRequest::MsgSend { target_id: Some(id), message: m, .. }
            if id == WORKER && m == message),
        "{:?}",
        seen[1]
    );
    let IpcRequest::ListSet {
        rows, display_only, ..
    } = &seen[2]
    else {
        panic!("the last request of sdd open is {:?}", seen[2]);
    };
    assert!(display_only);
    assert_eq!(rows[0].label, "🔄 Task one — worker");
    let registry = std::fs::read_to_string(dir.join("terminals.txt")).unwrap();
    assert_eq!(registry, format!("{WORKER} worker-1\n"));

    // 3. sdd wait: the old line is not the worker's report, so the wait goes
    // on (the screen is read once, at the start) until the new line is written.
    let mut wait = Running(
        cli_in(&server, temp.path())
            .args(["sdd", "wait", "--dir"])
            .arg(&dir)
            .arg("--file")
            .arg(&report)
            .args(["--status", PREFIX, "--tid", WORKER])
            .spawn()
            .unwrap(),
    );
    let peek = answer(&server, IpcResponse::ok_with_data("worker is busy\n"));
    assert!(
        matches!(&peek, IpcRequest::TerminalPeek { target_id, .. } if target_id == WORKER),
        "{peek:?}"
    );
    std::thread::sleep(Duration::from_millis(700));
    assert!(wait.still_running(), "the old status line ended the wait");
    append(&report, &format!("{NEW_STATUS}\n"));
    let code = wait.exit_within(LIMIT);
    assert_eq!(code, Some(0), "{}", wait.stderr());
    assert_eq!(wait.stdout().trim_end(), NEW_STATUS);

    // 4. sdd close --all: the tab is closed and the registry is empty.
    let close = Running(
        cli_in(&server, temp.path())
            .args(["sdd", "close", "--dir"])
            .arg(&dir)
            .arg("--all")
            .spawn()
            .unwrap(),
    );
    let req = answer(&server, IpcResponse::ok());
    assert!(
        matches!(&req, IpcRequest::TerminalClose { target_id, .. } if target_id == WORKER),
        "{req:?}"
    );
    let (code, out, err) = finish(close, LIMIT);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains(WORKER), "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.join("terminals.txt")).unwrap(),
        ""
    );
    assert!(server.try_recv().is_none(), "nothing else was asked");
}

/// A `msg list` table as noriba prints it: ID, ROLE, HOST, PORT.
fn table(rows: &[(&str, &str, &str, u16)]) -> String {
    let mut lines = vec![
        format!("{:<36} {:<15} {:<15} {:<6}", "ID", "ROLE", "HOST", "PORT"),
        "-".repeat(36 + 1 + 15 + 1 + 15 + 1 + 6),
    ];
    for (id, role, host, port) in rows {
        lines.push(format!("{id:<36} {role:<15} {host:<15} {port:<6}"));
    }
    lines.join("\n")
}

/// Two screen checks 60 s apart in real time, the pace `sdd wait` has no knob
/// for: a tab that noriba does not know and `msg list` does not show is gone
/// after the second one.
#[test]
fn a_tab_noriba_does_not_know_is_gone_after_two_checks_and_the_wait_exits_three() {
    let server = unique_server();
    let temp = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let listed = table(&[(CALLER, "controller", "HOST-A", 41100)]);
    let child = Running(
        cli_in(&server, temp.path())
            .args(["sdd", "wait", "--dir"])
            .arg(work.path())
            .arg("--file")
            .arg(work.path().join("report.md"))
            .args(["--status", PREFIX, "--tid", MISSING])
            .spawn()
            .unwrap(),
    );
    let long = Duration::from_secs(90);
    for round in 0..2 {
        let peek = answer_within(&server, IpcResponse::err("terminal not found"), long);
        assert!(
            matches!(&peek, IpcRequest::TerminalPeek { target_id, .. } if target_id == MISSING),
            "round {round}: {peek:?}"
        );
        let list = answer_within(&server, IpcResponse::ok_with_data(listed.clone()), long);
        assert!(
            matches!(list, IpcRequest::MsgList { .. }),
            "round {round}: {list:?}"
        );
    }
    let (code, out, err) = finish(child, Duration::from_secs(20));
    assert_eq!(code, Some(3), "{err}");
    assert!(out.starts_with("gone: "), "{out}");
    assert!(out.contains(MISSING), "{out}");
}

#[test]
fn hosts_leaves_out_this_noribas_own_host_and_port_and_sends_nothing() {
    let server = unique_server();
    let temp = tempfile::tempdir().unwrap();
    let listed = table(&[
        (CALLER, "controller", "HOST-A", 41100),
        (WORKER, "worker-1", "HOST-A", 41100),
        (PEER, "builder", "HOST-B", 41100),
    ]);
    let child = Running(
        cli_in(&server, temp.path())
            .args(["sdd", "hosts"])
            .spawn()
            .unwrap(),
    );
    let req = answer(&server, IpcResponse::ok_with_data(listed));
    assert!(matches!(req, IpcRequest::MsgList { .. }), "{req:?}");
    let (code, out, err) = finish(child, LIMIT);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("HOST-B:41100"), "{out}");
    assert!(out.contains(PEER) && out.contains("builder"), "{out}");
    assert!(!out.contains("HOST-A"), "{out}");
    assert!(!out.contains(WORKER), "{out}");
    assert!(server.try_recv().is_none(), "hosts asks only for the list");
}
