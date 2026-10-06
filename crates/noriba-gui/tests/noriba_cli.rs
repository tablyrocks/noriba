//! `noriba-cli` end-to-end tests (v0.5.0 file viewer, Task 12). The real
//! `noriba-cli` binary runs against an in-process `IpcServer` on a unique
//! endpoint; it touches no user data. The GUI `noriba` is never launched.

use std::process::Command;
use std::time::Duration;

use noriba_gui::viewer::ipc::IpcServer;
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
    assert_eq!(
        req,
        IpcRequest::Open {
            terminal: "tid-1".into(),
            path: dir.path().join("docs").join("a b.md")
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
    for _ in 0..5 {
        let mut child = cli()
            .arg("--help")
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
