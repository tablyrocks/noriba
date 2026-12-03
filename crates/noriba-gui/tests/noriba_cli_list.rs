//! `noriba-cli list set` and `list clear` end-to-end (#298). The real
//! `noriba-cli` binary runs against an in-process `IpcServer` on a unique
//! endpoint; it touches no user data. The GUI `noriba` is never launched.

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
        .env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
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
    fn stderr(&mut self) -> String {
        let mut text = String::new();
        let _ = self.0.stderr.take().unwrap().read_to_string(&mut text);
        text
    }
}

fn run_bytes(args: &[&str], input: &[u8], reply: IpcResponse) -> (i32, String, Option<IpcRequest>) {
    run_bytes_in(None, args, input, reply)
}

/// `run_bytes` with the CLI's working directory set to `dir` when given.
fn run_bytes_in(
    dir: Option<&std::path::Path>,
    args: &[&str],
    input: &[u8],
    reply: IpcResponse,
) -> (i32, String, Option<IpcRequest>) {
    let server = unique_server();
    let mut cmd = cli_in(&server);
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let mut child = Running(cmd.args(args).spawn().unwrap());
    let mut stdin = child.0.stdin.take().unwrap();
    stdin.write_all(input).unwrap();
    drop(stdin);

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut req = None;
    let code = loop {
        if req.is_none()
            && let Some(p) = server.try_recv()
        {
            req = Some(p.request.clone());
            p.reply(reply.clone());
        }
        if let Some(status) = child.0.try_wait().unwrap() {
            break status.code().unwrap_or(-1);
        }
        assert!(Instant::now() < deadline, "noriba-cli is still running");
        std::thread::sleep(Duration::from_millis(10));
    };

    if req.is_none() {
        let poll_until = Instant::now() + Duration::from_millis(300);
        while Instant::now() < poll_until {
            if let Some(p) = server.try_recv() {
                req = Some(p.request.clone());
                p.reply(reply);
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    (code, child.stderr(), req)
}

/// Run `noriba-cli <args>` with `input` on stdin; the fake server answers
/// `reply` when a request arrives. Returns (exit code, stderr, request).
fn run(args: &[&str], input: &str, reply: IpcResponse) -> (i32, String, Option<IpcRequest>) {
    run_bytes(args, input.as_bytes(), reply)
}

#[test]
fn piped_rows_become_one_list_set_request() {
    let (code, stderr, req) = run(
        &["list", "set", "--title", "Issues"],
        "#1 First\thttps://example.com/i/1\nreadme\tREADME.md\n",
        IpcResponse::ok_with_data("2"),
    );
    assert_eq!(code, 0, "{stderr}");
    let Some(IpcRequest::ListSet {
        terminal,
        title,
        rows,
        display_only,
    }) = req
    else {
        panic!("{req:?}")
    };
    assert!(!display_only);
    assert_eq!(terminal, "tid-1");
    assert_eq!(title.as_deref(), Some("Issues"));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].label, "#1 First");
    assert!(
        matches!(&rows[1].open, Some(noriba_viewer::list::ListOpen::File { path, .. }) if path.is_absolute())
    );
}

#[test]
fn display_only_sends_the_flag_and_plain_rows() {
    // README.md really exists in the CLI's cwd, so only the flag reaching
    // `parse_rows` can keep the second row from finding it.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("README.md"), "# r\n").unwrap();
    let input = "\u{2705} Task 1\n\u{1F504} Task 2 \u{2014} README.md\n";

    let (code, stderr, req) = run_bytes_in(
        Some(dir.path()),
        &["list", "set", "--display-only"],
        input.as_bytes(),
        IpcResponse::ok_with_data("2"),
    );
    assert_eq!(code, 0, "{stderr}");
    let Some(IpcRequest::ListSet {
        rows, display_only, ..
    }) = req
    else {
        panic!("{req:?}")
    };
    assert!(display_only);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.open.is_none()), "{rows:?}");
    assert_eq!(rows[0].insert, rows[0].label);

    // Control: without the flag the same input finds README.md.
    let (code, stderr, req) = run_bytes_in(
        Some(dir.path()),
        &["list", "set"],
        input.as_bytes(),
        IpcResponse::ok_with_data("2"),
    );
    assert_eq!(code, 0, "{stderr}");
    let Some(IpcRequest::ListSet {
        rows, display_only, ..
    }) = req
    else {
        panic!("{req:?}")
    };
    assert!(!display_only);
    assert!(
        matches!(&rows[1].open, Some(noriba_viewer::list::ListOpen::File { path, .. })
            if path.ends_with("README.md")),
        "{:?}",
        rows[1].open
    );
}

#[test]
fn no_rows_clears_and_list_clear_sends_clear() {
    let (code, _, req) = run(&["list", "set"], "\n\n", IpcResponse::ok());
    assert_eq!(code, 0);
    assert_eq!(
        req,
        Some(IpcRequest::ListClear {
            terminal: "tid-1".into()
        })
    );
    let (code, _, req) = run(&["list", "clear"], "", IpcResponse::ok());
    assert_eq!(code, 0);
    assert_eq!(
        req,
        Some(IpcRequest::ListClear {
            terminal: "tid-1".into()
        })
    );
}

#[test]
fn a_bad_row_or_an_oversized_list_exits_2_before_any_request() {
    let (code, stderr, req) = run(&["list", "set"], "a\tb\tc\n", IpcResponse::ok());
    assert_eq!((code, req), (2, None));
    assert_eq!(
        stderr,
        "noriba-cli list set: line 1: more than one tab (expected <label><TAB><target>)\n"
    );

    let many: String = (0..201).map(|i| format!("f{i}.md\n")).collect();
    let (code, stderr, req) = run(&["list", "set"], &many, IpcResponse::ok());
    assert_eq!((code, req), (2, None));
    assert_eq!(
        stderr,
        "noriba-cli list set: too many rows (201; 200 at most)\n"
    );

    // 200 rows of long labels and long paths pass every per-row limit but not the request size.
    let label = "x".repeat(200);
    let big: String = (0..200)
        .map(|i| format!("{label}\t{}/{i}.md\n", "d".repeat(300)))
        .collect();
    let (code, stderr, req) = run(&["list", "set"], &big, IpcResponse::ok());
    assert_eq!((code, req), (2, None));
    assert!(
        stderr.starts_with("noriba-cli list set: the list is too large ("),
        "{stderr}"
    );
}

#[test]
fn a_file_target_with_a_hidden_character_is_refused_before_any_request() {
    let (code, stderr, req) = run(
        &["list", "set"],
        "report\tdocs/x\u{202e}cod.xlsx\n",
        IpcResponse::ok(),
    );
    assert_eq!((code, req), (2, None));
    assert_eq!(
        stderr,
        "noriba-cli list set: line 1: the target has a hidden or control character\n"
    );
}

#[test]
fn input_that_is_not_utf8_is_refused() {
    let (code, stderr, req) = run_bytes(&["list", "set"], &[0xff, 0xfe, b'\n'], IpcResponse::ok());
    assert_eq!((code, req), (2, None));
    assert_eq!(
        stderr,
        "noriba-cli list set: the input is not valid UTF-8\n"
    );
}

#[test]
fn a_refusal_from_noriba_exits_1_with_its_reason() {
    let (code, stderr, _) = run(
        &["list", "set"],
        "a.md\n",
        IpcResponse::err("unknown terminal"),
    );
    assert_eq!(code, 1);
    assert_eq!(stderr, "noriba-cli: unknown terminal\n");
}

/// PowerShell's `ls` reaches a native command as table text (#298): only the
/// row naming an existing file gets a target.
#[test]
fn a_table_listing_finds_the_file_in_its_row_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("README.md"), "# r\n").unwrap();
    std::fs::create_dir(dir.path().join("docs")).unwrap();
    let input = [
        "Mode                 LastWriteTime         Length Name\n",
        "----                 -------------         ------ ----\n",
        "-a---          2026/11/30    14:28           1234 README.md\n",
        "d----          2026/11/10    14:28                docs\n",
    ]
    .concat();
    let (code, stderr, req) = run_bytes_in(
        Some(dir.path()),
        &["list", "set"],
        input.as_bytes(),
        IpcResponse::ok_with_data("4"),
    );
    assert_eq!(code, 0, "{stderr}");
    let Some(IpcRequest::ListSet { rows, .. }) = req else {
        panic!("{req:?}")
    };
    assert_eq!(rows.len(), 4);
    assert!(rows[0].open.is_none() && rows[1].open.is_none());
    assert!(
        matches!(&rows[2].open, Some(noriba_viewer::list::ListOpen::File { path, .. })
            if path.is_absolute() && path.ends_with("README.md")),
        "{:?}",
        rows[2].open
    );
    assert_eq!(rows[2].insert, "README.md");
    assert!(rows[3].open.is_none());
}
