//! `noriba-cli` end-to-end tests (v0.5.0 file viewer, Task 12). The real
//! `noriba-cli` binary runs against an in-process `IpcServer` on a unique
//! endpoint; it touches no user data. The GUI `noriba` is never launched.

use std::process::Command;
use std::time::Duration;

use noriba_gui::viewer::ipc::IpcServer;
use noriba_viewer::location::Location;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

fn cli() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_noriba-cli"));
    c.env_remove("NORIBA_TERMINAL_ID")
        .env_remove("NORIBA_IPC")
        .env_remove("WSL_DISTRO_NAME");
    c
}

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

#[test]
fn open_sends_an_absolute_path_and_exits_zero() {
    let server = unique_server();
    let dir = tempfile::tempdir().unwrap();
    let child = cli()
        .current_dir(dir.path())
        .env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint())
        .args(["open", "docs/a b.md"])
        .spawn()
        .unwrap();
    let req = answer(&server, IpcResponse::ok());
    // The CLI joins the argument onto its working directory as the OS reports
    // it: on unix `getcwd` returns the physical path (macOS temp dirs live
    // under the `/var` -> `/private/var` symlink), on Windows the path as set.
    #[cfg(unix)]
    let base = dir.path().canonicalize().unwrap();
    #[cfg(not(unix))]
    let base = dir.path().to_path_buf();
    assert_eq!(
        req,
        IpcRequest::Open {
            terminal: "tid-1".into(),
            path: base.join("docs").join("a b.md"),
            at: None,
        }
    );
    assert_eq!(child.wait_with_output().unwrap().status.code(), Some(0));
}

#[test]
fn a_refusal_prints_the_reason_and_exits_one() {
    let server = unique_server();
    let child = cli()
        .env("NORIBA_TERMINAL_ID", "t")
        .env("NORIBA_IPC", server.endpoint())
        .args(["open", "x.md"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    answer(&server, IpcResponse::err("no such file: x.md"));
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("no such file"));
}

#[test]
fn outside_noriba_exits_two() {
    let out = cli().args(["open", "a.md"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("noriba"),
        "{out:?}"
    );
}

fn nobody_endpoint() -> &'static str {
    if cfg!(windows) {
        r"\\.\pipe\noriba-nobody-1"
    } else {
        "/nonexistent/noriba.sock"
    }
}

#[test]
fn unreachable_endpoint_exits_one() {
    let out = cli()
        .env("NORIBA_TERMINAL_ID", "t")
        .env("NORIBA_IPC", nobody_endpoint())
        .args(["close"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn usage_errors_exit_two_and_help_exits_zero() {
    assert_eq!(cli().output().unwrap().status.code(), Some(2));
    assert_eq!(
        cli().args(["open"]).output().unwrap().status.code(),
        Some(2)
    );
    assert_eq!(
        cli().args(["bogus"]).output().unwrap().status.code(),
        Some(2)
    );
    let help = cli().arg("--help").output().unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("noriba-cli open"));
}

/// Per-command help is a pure local answer: stdout only, exit 0, and no
/// noriba (no terminal id, no endpoint) is needed to read it.
#[test]
fn child_help_prints_on_stdout_and_exits_zero_outside_noriba() {
    for (args, head) in [
        (["msg", "send", "--help"], "noriba-cli msg send:"),
        (["view", "open", "-h"], "noriba-cli view open:"),
        (["terminal", "open", "--help"], "noriba-cli terminal open:"),
    ] {
        let out = cli().args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        assert!(out.stderr.is_empty(), "{args:?}: {out:?}");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.starts_with(head), "{args:?}: {text}");
    }
}

/// A group's help exits 0 on stdout and lists its children; a bare group is a
/// usage error (exit 2) that lists them on stderr.
#[test]
fn group_help_exits_zero_and_a_bare_group_exits_two() {
    let help = cli().args(["view", "--help"]).output().unwrap();
    assert_eq!(help.status.code(), Some(0), "{help:?}");
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.starts_with("noriba-cli view:"), "{text}");
    assert!(text.contains("goto"), "{text}");
    assert!(help.stderr.is_empty(), "{help:?}");
    let bare = cli().arg("msg").output().unwrap();
    assert_eq!(bare.status.code(), Some(2), "{bare:?}");
    let err = String::from_utf8_lossy(&bare.stderr);
    assert!(err.starts_with("noriba-cli msg:"), "{err}");
    assert!(err.contains("send"), "{err}");
    assert!(bare.stdout.is_empty(), "{bare:?}");
}

/// A path that is not valid UTF-8 cannot be sent as JSON: the CLI reports it
/// and exits 1 without reaching the endpoint.
#[test]
fn a_non_utf8_path_is_reported_and_exits_one() {
    #[cfg(windows)]
    let bad = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0x61, 0xD800, 0x2E, 0x6D, 0x64])
    };
    #[cfg(unix)]
    let bad = {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(b"a\xff.md").to_os_string()
    };
    let out = cli()
        .env("NORIBA_TERMINAL_ID", "t")
        .env("NORIBA_IPC", nobody_endpoint())
        .arg("open")
        .arg(&bad)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.starts_with("noriba-cli: "), "{err}");
    assert!(!err.contains("cannot reach"), "{err}");
}

/// Output to a closed stdout must not panic (exit 101): help still exits 0.
/// The read end is dropped right after spawn, so the child's write normally
/// fails; if the child wins the race the run is still valid, only weaker.
#[test]
fn help_with_a_closed_stdout_still_exits_zero_without_panicking() {
    for args in [&["--help"][..], &["msg", "send", "--help"][..]] {
        for _ in 0..5 {
            let mut child = cli()
                .args(args)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            drop(child.stdout.take());
            let out = child.wait_with_output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{out:?}");
            assert!(
                !String::from_utf8_lossy(&out.stderr).contains("panicked"),
                "{out:?}"
            );
        }
    }
}

/// Several `noriba-cli` processes at once against one server all get their
/// answer: the server always has a listening pipe instance and the Windows
/// client retries a busy pipe within its budget. Bounded: each CLI gives up
/// after about 6 s and the answering loop stops after 15 s.
#[test]
fn concurrent_clis_all_succeed() {
    const N: usize = 8;
    let server = unique_server();
    let children: Vec<_> = (0..N)
        .map(|i| {
            cli()
                .env("NORIBA_TERMINAL_ID", format!("t{i}"))
                .env("NORIBA_IPC", server.endpoint())
                .arg("close")
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let mut answered = 0;
    while answered < N && std::time::Instant::now() < deadline {
        match server.try_recv() {
            Some(p) => {
                p.reply(IpcResponse::ok());
                answered += 1;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
    }
    assert_eq!(answered, N);
}

/// A busy pipe is retried, not reported: the only instance of a one-instance
/// pipe is held by another client for 500 ms, and the CLI still gets through
/// once it is free (it used to exit 1 on the first `ERROR_PIPE_BUSY`).
#[cfg(windows)]
#[test]
fn a_busy_pipe_is_retried_until_it_is_free() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::core::PCWSTR;

    let name = format!(
        r"\\.\pipe\noriba-cli-busy-{}",
        uuid::Uuid::new_v4().simple()
    );
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated name; default security.
    let h = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            4096,
            4096,
            0,
            None,
        )
    };
    assert!(!h.is_invalid(), "{}", std::io::Error::last_os_error());
    // SAFETY: the File owns the pipe handle from here on.
    let server = unsafe { std::fs::File::from_raw_handle(h.0 as *mut _) };
    // Occupy the only instance.
    let blocker = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&name)
        .unwrap();
    let child = cli()
        .env("NORIBA_TERMINAL_ID", "t")
        .env("NORIBA_IPC", &name)
        .arg("close")
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    drop(blocker);
    // Free the instance and serve one request on a helper thread, so a CLI
    // that gave up early cannot leave this test blocked in ConnectNamedPipe.
    let serve = std::thread::spawn(move || -> String {
        let raw = HANDLE(server.as_raw_handle() as _);
        // SAFETY: a valid pipe handle owned by `server`.
        unsafe {
            let _ = DisconnectNamedPipe(raw);
            if let Err(e) = ConnectNamedPipe(raw, None) {
                assert_eq!(e.code(), ERROR_PIPE_CONNECTED.to_hresult(), "{e}");
            }
        }
        let mut line = String::new();
        let _ = BufReader::new(&server).read_line(&mut line);
        let _ = (&server)
            .write_all(noriba_viewer::protocol::encode_response(&IpcResponse::ok()).as_bytes());
        line
    });
    let out = child.wait_with_output().unwrap();
    if out.status.code() != Some(0) {
        // Unblock the helper with a connection of our own.
        if let Ok(mut c) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&name)
        {
            let _ = c.write_all(b"x\n");
        }
    }
    let line = serve.join().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(line.contains("close"), "{line}");
}

/// Run `noriba-cli <args>` against a fake server that answers `reply`;
/// returns the request it saw, the process output and the cwd it ran in.
fn run_view(
    args: &[&str],
    reply: IpcResponse,
) -> (IpcRequest, std::process::Output, std::path::PathBuf) {
    let server = unique_server();
    let dir = tempfile::tempdir().unwrap();
    let child = cli()
        .current_dir(dir.path())
        .env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint())
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let req = answer(&server, reply);
    let out = child.wait_with_output().unwrap();
    #[cfg(unix)]
    let base = dir.path().canonicalize().unwrap();
    #[cfg(not(unix))]
    let base = dir.path().to_path_buf();
    (req, out, base)
}

#[test]
fn view_goto_and_find_send_their_requests_and_print_the_data() {
    let t = || "tid-1".to_string();
    let (req, out, _) = run_view(
        &["view", "goto", "12"],
        IpcResponse::ok_with_data("docs/a.md:12 \"x\""),
    );
    assert_eq!(
        req,
        IpcRequest::Goto {
            terminal: t(),
            at: Location::Lines {
                first: 12,
                last: 12
            }
        }
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "docs/a.md:12 \"x\"\n");
    assert_eq!(out.status.code(), Some(0));

    let (req, out, _) = run_view(
        &["view", "find", "quick", "brown", "--nth", "2"],
        IpcResponse::ok_with_data("hit"),
    );
    assert_eq!(
        req,
        IpcRequest::Find {
            terminal: t(),
            query: "quick brown".into(),
            list: false,
            nth: Some(2)
        }
    );
    assert_eq!(out.status.code(), Some(0));

    let (req, _, _) = run_view(&["view", "find", "--prev"], IpcResponse::ok());
    assert_eq!(
        req,
        IpcRequest::FindStep {
            terminal: t(),
            forward: false
        }
    );
    let (req, _, _) = run_view(&["view", "outline"], IpcResponse::ok());
    assert_eq!(req, IpcRequest::Outline { terminal: t() });
    let (req, _, _) = run_view(&["view", "status"], IpcResponse::ok());
    assert_eq!(
        req,
        IpcRequest::ViewStatus {
            terminal: t(),
            slot: None
        }
    );
}

#[test]
fn view_open_with_a_location_sends_at_and_warns_when_it_is_ignored() {
    let (req, out, base) = run_view(&["view", "open", "docs/a b.md:12"], IpcResponse::ok());
    assert_eq!(
        req,
        IpcRequest::Open {
            terminal: "tid-1".into(),
            path: base.join("docs").join("a b.md"),
            at: Some(Location::Lines {
                first: 12,
                last: 12
            }),
        }
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("this noriba ignored the location (update noriba)"),
        "{out:?}"
    );

    let (_, out, _) = run_view(
        &["view", "open", "docs/a b.md:12"],
        IpcResponse::ok_with_data("docs/a b.md:12"),
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "docs/a b.md:12\n");
    assert!(!String::from_utf8_lossy(&out.stderr).contains("ignored"));

    // No location asked: an `ok` without data is the normal answer.
    let (_, out, _) = run_view(&["view", "open", "docs/a.md"], IpcResponse::ok());
    assert!(String::from_utf8_lossy(&out.stderr).is_empty(), "{out:?}");
}

#[test]
fn an_old_noriba_is_named_when_it_rejects_a_new_op() {
    let (_, out, _) = run_view(
        &["view", "goto", "12"],
        IpcResponse::err("bad request: unknown variant `goto`, expected one of `open`, `close`"),
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("does not support `view goto` (update noriba)"),
        "{out:?}"
    );
}

/// #74: a request answered "messaging is starting, retry" is resent until the
/// project's host is ready, within one CLI invocation.
#[test]
fn a_starting_host_is_retried_until_it_answers() {
    let server = unique_server();
    let child = cli()
        .env("NORIBA_TERMINAL_ID", "t")
        .env("NORIBA_IPC", server.endpoint())
        .args(["msg", "status"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..3 {
        answer(
            &server,
            IpcResponse::err(noriba_viewer::protocol::MSG_STARTING),
        );
    }
    let req = answer(&server, IpcResponse::ok());
    assert!(matches!(req, IpcRequest::MsgStatus { .. }), "{req:?}");
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
}

/// #332: only "messaging is starting" is retried; a passcode that is loading
/// or unreadable is answered once and shown (the user has a dialog to answer
/// or a setting to fix, so resending would only hide it for 5 s).
#[test]
fn a_passcode_loading_or_unreadable_is_not_retried() {
    for text in [
        noriba_viewer::protocol::MSG_PASSCODE_LOADING,
        noriba_viewer::protocol::MSG_PASSCODE_UNREADABLE,
    ] {
        let server = unique_server();
        let child = cli()
            .env("NORIBA_TERMINAL_ID", "t")
            .env("NORIBA_IPC", server.endpoint())
            .args(["msg", "status"])
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        answer(&server, IpcResponse::err(text));
        let out = child.wait_with_output().unwrap();
        assert_ne!(out.status.code(), Some(0), "{out:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(text),
            "{out:?}"
        );
        assert!(server.try_recv().is_none(), "{text:?} must not be resent");
    }
}

/// Spec D5: an agent must never be able to send a reply to another machine's
/// terminal, so `noriba-cli` has no verb for remote input. Every spelling
/// is a usage error (exit 2) that reaches no IPC endpoint.
#[test]
fn the_cli_has_no_way_to_send_remote_input() {
    let server = unique_server();
    for args in [
        &["msg", "input", "tid", "hello"][..],
        &["msg", "key", "tid", "enter"][..],
        &["msg", "reply", "tid", "hello"][..],
        &["input"][..],
        &["input", "hello"][..],
        &["key", "enter"][..],
    ] {
        let out = cli()
            .env("NORIBA_TERMINAL_ID", "tid-1")
            .env("NORIBA_IPC", server.endpoint())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
    }
    assert!(server.try_recv().is_none(), "no request may reach the host");
}

/// `terminal open --cwd <PATH>`: a relative path is resolved against the
/// CLI's own working directory (where the user typed it), not left for noriba
/// to resolve against its own; an absolute path is sent as is.
#[test]
fn terminal_open_resolves_a_relative_cwd_against_the_cli_cwd() {
    let cwd_of = |req: IpcRequest| match req {
        IpcRequest::TerminalOpen { cwd, .. } => cwd,
        other => panic!("unexpected: {other:?}"),
    };
    let (req, out, base) = run_view(
        &["terminal", "open", "--cwd", "sub/dir"],
        IpcResponse::ok_with_data("tid-2"),
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(cwd_of(req), Some(base.join("sub").join("dir")));

    let (req, out, base) = run_view(
        &["term", "open", "--cwd=."],
        IpcResponse::ok_with_data("tid-2"),
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(cwd_of(req), Some(base.join(".")));

    let abs = std::env::temp_dir();
    let abs_arg = abs.to_str().unwrap();
    let (req, out, _) = run_view(
        &["terminal", "open", "--cwd", abs_arg],
        IpcResponse::ok_with_data("tid-2"),
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(cwd_of(req), Some(abs));

    let (req, _, _) = run_view(&["terminal", "open"], IpcResponse::ok_with_data("tid-2"));
    assert_eq!(cwd_of(req), None, "no --cwd: noriba picks the caller's cwd");
}

fn cli_in(server: &IpcServer) -> Command {
    let mut c = cli();
    c.env("NORIBA_TERMINAL_ID", "tid-1")
        .env("NORIBA_IPC", server.endpoint());
    c
}

#[test]
fn view_open_with_a_url_sends_open_url_without_resolving_a_path() {
    let cases: [&[&str]; 2] = [
        &["view", "open", "https://a.example/x"],
        &["open", "https://a.example/x"],
    ];
    for args in cases {
        let (req, out, _) = run_view(args, IpcResponse::ok());
        assert_eq!(
            req,
            IpcRequest::OpenUrl {
                terminal: "tid-1".into(),
                url: "https://a.example/x".into(),
            },
            "{args:?}"
        );
        assert_eq!(out.status.code(), Some(0));
    }
}

#[test]
fn view_open_refuses_a_bad_url_locally() {
    let server = unique_server();
    let out = cli_in(&server)
        .args(["view", "open", "https://user:pw@a.example/"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("userinfo"), "{err}");
    assert!(!err.contains("pw@"), "{err}");
    std::thread::sleep(Duration::from_millis(100));
    assert!(server.try_recv().is_none(), "nothing may be sent");
}

#[test]
fn view_open_url_with_at_is_a_usage_error() {
    let server = unique_server();
    let out = cli_in(&server)
        .args(["view", "open", "https://a.example/x", "p.3"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("URL"),
        "{out:?}"
    );
    std::thread::sleep(Duration::from_millis(100));
    assert!(server.try_recv().is_none());
}

#[test]
fn a_relative_path_named_like_http_is_still_a_file() {
    let (req, out, _) = run_view(&["view", "open", "http-notes.md"], IpcResponse::ok());
    assert!(
        matches!(&req, IpcRequest::Open { path, at: None, .. } if path.ends_with("http-notes.md")),
        "{req:?}"
    );
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn close_and_status_send_the_chosen_slot() {
    use noriba_viewer::protocol::Slot;
    let cases: [(&[&str], Option<Slot>, bool); 4] = [
        (&["view", "close", "--web"], Some(Slot::Web), true),
        (&["view", "close", "--file"], Some(Slot::File), true),
        (&["view", "status", "--web"], Some(Slot::Web), false),
        (&["view", "status"], None, false),
    ];
    for (args, slot, is_close) in cases {
        let (req, out, _) = run_view(args, IpcResponse::ok());
        let terminal = "tid-1".to_string();
        let want = if is_close {
            IpcRequest::Close { terminal, slot }
        } else {
            IpcRequest::ViewStatus { terminal, slot }
        };
        assert_eq!(req, want, "{args:?}");
        assert_eq!(out.status.code(), Some(0));
    }
}

#[test]
fn view_status_prints_the_host_answer_as_is() {
    let (_, out, _) = run_view(
        &["view", "status", "--web"],
        IpcResponse::ok_with_data("https://a.example/p (Web, \"T\")"),
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "https://a.example/p (Web, \"T\")\n"
    );
}

/// An older noriba knows `view open` for files but not the URL op: the text
/// must name the URL form, not claim `view open` is unsupported.
#[test]
fn an_old_noriba_rejecting_a_url_open_names_the_url_form() {
    let (req, out, _) = run_view(
        &["view", "open", "https://a.example/"],
        IpcResponse::err("bad request: unknown variant `openurl`, expected one of `open`, `close`"),
    );
    assert!(matches!(req, IpcRequest::OpenUrl { .. }), "{req:?}");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("`view open <URL>`"), "{err}");
    assert!(!err.contains("`view open` ("), "{err}");
}
