//! IPC server tests (v0.5.0 file viewer, Task 11). Every test serves a
//! unique endpoint, never the real one.

use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use noriba_gui::viewer::ipc::IpcServer;
use noriba_viewer::protocol::{IpcRequest, IpcResponse, decode_response, encode_request};

fn unique_endpoint() -> String {
    let key = format!("test{}", uuid::Uuid::new_v4().simple());
    if cfg!(windows) {
        noriba_viewer::protocol::ipc_endpoint_name(&key, std::process::id())
    } else {
        std::env::temp_dir()
            .join(noriba_viewer::protocol::ipc_endpoint_name(
                &key[..12],
                std::process::id(),
            ))
            .display()
            .to_string()
    }
}

fn send_raw(endpoint: &str, line: &str) -> String {
    #[cfg(windows)]
    let mut s = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(endpoint)
        .unwrap();
    #[cfg(unix)]
    let mut s = std::os::unix::net::UnixStream::connect(endpoint).unwrap();
    s.write_all(line.as_bytes()).unwrap();
    let mut out = String::new();
    BufReader::new(s).read_line(&mut out).unwrap();
    out
}

fn close_request(terminal: &str) -> String {
    encode_request(&IpcRequest::Close {
        terminal: terminal.into(),
        slot: None,
    })
    .unwrap()
}

fn serve_once(server: &IpcServer, answer: IpcResponse) -> IpcRequest {
    for _ in 0..250 {
        if let Some(p) = server.try_recv() {
            let req = p.request.clone();
            p.reply(answer);
            return req;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no request");
}

#[test]
fn a_request_reaches_the_queue_and_the_reply_reaches_the_client() {
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let ep = server.endpoint().to_string();
    let client = std::thread::spawn(move || send_raw(&ep, &close_request("t")));
    assert_eq!(
        serve_once(&server, IpcResponse::ok()),
        IpcRequest::Close {
            terminal: "t".into(),
            slot: None
        }
    );
    assert!(
        decode_response(client.join().unwrap().trim_end())
            .unwrap()
            .ok
    );
}

#[test]
fn garbage_and_oversized_requests_get_errors_without_reaching_the_queue() {
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let r = send_raw(server.endpoint(), "not json\n");
    assert!(!decode_response(r.trim_end()).unwrap().ok);
    let big = format!(
        "{}\n",
        "x".repeat(noriba_viewer::protocol::MAX_REQUEST_BYTES + 1)
    );
    let r = send_raw(server.endpoint(), &big);
    assert!(!decode_response(r.trim_end()).unwrap().ok);
    assert!(server.try_recv().is_none());
}

#[test]
fn no_reply_within_the_timeout_answers_not_responding() {
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let ep = server.endpoint().to_string();
    let started = std::time::Instant::now();
    let r = send_raw(&ep, &close_request("t"));
    let resp = decode_response(r.trim_end()).unwrap();
    assert!(!resp.ok && resp.error.unwrap().contains("not responding"));
    assert!(started.elapsed() >= noriba_gui::viewer::ipc::REPLY_TIMEOUT);
}

/// A client that connects and never sends cannot pin its connection: the
/// server gives up on the read (unix read timeout / Windows watchdog),
/// answers with an error and closes the connection.
#[test]
fn a_client_that_never_sends_is_cut_off() {
    let server =
        IpcServer::start_with_io_limit(unique_endpoint(), Duration::from_millis(300)).unwrap();
    #[cfg(windows)]
    let s = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(server.endpoint())
        .unwrap();
    #[cfg(unix)]
    let s = std::os::unix::net::UnixStream::connect(server.endpoint()).unwrap();
    let started = std::time::Instant::now();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let _ = BufReader::new(s).read_line(&mut out);
        let _ = tx.send(out);
    });
    let out = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("the server closed the stalled connection");
    assert!(started.elapsed() < Duration::from_secs(5));
    let resp = decode_response(out.trim_end()).unwrap();
    assert!(!resp.ok, "{resp:?}");
    assert!(server.try_recv().is_none());
}

#[test]
fn several_requests_are_served_in_turn() {
    let server = IpcServer::start(unique_endpoint()).unwrap();
    for i in 0..3 {
        let ep = server.endpoint().to_string();
        let t = format!("t{i}");
        let c = std::thread::spawn(move || send_raw(&ep, &close_request(&t)));
        serve_once(&server, IpcResponse::ok());
        assert!(decode_response(c.join().unwrap().trim_end()).unwrap().ok);
    }
}

#[cfg(windows)]
#[test]
fn a_second_server_on_the_same_endpoint_is_refused() {
    let ep = unique_endpoint();
    let _first = IpcServer::start(ep.clone()).unwrap();
    assert!(IpcServer::start(ep).is_err());
}

/// AppKit exits without dropping the server: `remove_sockets_at_exit`
/// (called from `applicationWillTerminate:`) removes the socket, and a later
/// drop is harmless.
#[cfg(unix)]
#[test]
fn the_socket_is_removed_at_exit_without_a_drop() {
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let path = std::path::PathBuf::from(server.endpoint());
    assert!(path.exists());
    // `remove_sockets_at_exit` removes every live server's socket; other
    // tests run servers in parallel, so only this one is picked here.
    noriba_gui::viewer::ipc::remove_live_sockets_where(|p| p == path);
    assert!(!path.exists());
    drop(server);
}

#[cfg(unix)]
#[test]
fn the_socket_is_private_and_removed_on_drop() {
    use std::os::unix::fs::PermissionsExt;
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let path = std::path::PathBuf::from(server.endpoint());
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    drop(server);
    assert!(!path.exists());
}

/// The SIDs granted by the DACL of the pipe `endpoint`, read through a client handle.
#[cfg(windows)]
fn pipe_dacl_sids(endpoint: &str) -> Vec<String> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
    };
    use windows::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, GetAce, PSECURITY_DESCRIPTOR, PSID,
    };
    use windows::core::PWSTR;

    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(endpoint)
        .unwrap();
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: a valid open handle and valid out pointers.
    let status = unsafe {
        GetSecurityInfo(
            HANDLE(file.as_raw_handle()),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut dacl),
            None,
            Some(&mut sd),
        )
    };
    assert_eq!(status.0, 0, "GetSecurityInfo failed: {status:?}");
    assert!(!dacl.is_null(), "the pipe has no DACL");
    // SAFETY: `dacl` points into `sd`, alive until LocalFree below.
    let count = unsafe { (*dacl).AceCount };
    let mut sids = Vec::new();
    for i in 0..u32::from(count) {
        let mut ace = std::ptr::null_mut();
        // SAFETY: `i` is below AceCount.
        unsafe { GetAce(dacl, i, &mut ace) }.unwrap();
        // SAFETY: the DACL only holds access-allowed ACEs (checked by the SID
        // comparison in the test); SidStart begins the SID.
        let sid = unsafe {
            PSID(std::ptr::addr_of_mut!((*ace.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast())
        };
        let mut wide = PWSTR::null();
        // SAFETY: a valid SID inside the ACL.
        unsafe { ConvertSidToStringSidW(sid, &mut wide) }.unwrap();
        // SAFETY: a NUL-terminated string from LocalAlloc.
        sids.push(unsafe { wide.to_string() }.unwrap());
        // SAFETY: freeing that string.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(wide.0.cast())));
        }
    }
    // SAFETY: allocated by GetSecurityInfo.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }
    sids
}

#[cfg(windows)]
fn current_user_sid() -> String {
    let out = std::process::Command::new("whoami")
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.trim()
        .split(',')
        .nth(1)
        .unwrap()
        .trim_matches('"')
        .to_string()
}

#[cfg(windows)]
#[test]
fn the_pipe_grants_only_the_current_user_and_system() {
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let mut sids = pipe_dacl_sids(server.endpoint());
    sids.sort();
    let mut expected = vec![current_user_sid(), "S-1-5-18".to_string()];
    expected.sort();
    assert_eq!(sids, expected);
}

/// 16 clients released together, 8 rounds: every request is answered. An
/// open may find every instance busy (`ERROR_PIPE_BUSY`, retried here as
/// `noriba-cli` does) but never fails any other way, and the server keeps
/// accepting after each burst.
#[cfg(windows)]
#[test]
fn racing_clients_are_all_served() {
    const THREADS: usize = 16;
    const ROUNDS: usize = 8;
    const ERROR_PIPE_BUSY: i32 = 231;
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(THREADS));
    let clients: Vec<_> = (0..THREADS)
        .map(|i| {
            let ep = server.endpoint().to_string();
            let barrier = barrier.clone();
            std::thread::spawn(move || -> Result<usize, String> {
                let mut busy = 0;
                for round in 0..ROUNDS {
                    barrier.wait();
                    let deadline = std::time::Instant::now() + Duration::from_secs(5);
                    let mut pipe = loop {
                        match std::fs::OpenOptions::new().read(true).write(true).open(&ep) {
                            Ok(p) => break p,
                            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                                busy += 1;
                                if std::time::Instant::now() > deadline {
                                    return Err(format!("{i}/{round}: busy for 5 s"));
                                }
                                std::thread::sleep(Duration::from_millis(1));
                            }
                            Err(e) => return Err(format!("{i}/{round}: {e}")),
                        }
                    };
                    pipe.write_all(close_request("t").as_bytes())
                        .map_err(|e| e.to_string())?;
                    let mut out = String::new();
                    BufReader::new(pipe)
                        .read_line(&mut out)
                        .map_err(|e| e.to_string())?;
                    if !decode_response(out.trim_end())
                        .map_err(|e| e.to_string())?
                        .ok
                    {
                        return Err(format!("{i}/{round}: refused"));
                    }
                }
                Ok(busy)
            })
        })
        .collect();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let mut answered = 0;
    while answered < THREADS * ROUNDS && std::time::Instant::now() < deadline {
        match server.try_recv() {
            Some(p) => {
                p.reply(IpcResponse::ok());
                answered += 1;
            }
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    for c in clients {
        c.join().unwrap().unwrap();
    }
    assert_eq!(answered, THREADS * ROUNDS);
}

/// v0.5.14: a `find` may wait for the page (pdf.js indexing a whole book):
/// its connection outlives the 5 s reply deadline of the other requests
/// (spec §6.4).
#[test]
fn a_find_request_waits_longer_than_five_seconds_for_its_answer() {
    let server = IpcServer::start(unique_endpoint()).unwrap();
    let ep = server.endpoint().to_string();
    let line = encode_request(&IpcRequest::Find {
        terminal: "t".into(),
        query: "fox".into(),
        list: false,
        nth: None,
    })
    .unwrap();
    let client = std::thread::spawn(move || send_raw(&ep, &line));
    let started = std::time::Instant::now();
    let p = loop {
        if let Some(p) = server.try_recv() {
            break p;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "no request");
        std::thread::sleep(Duration::from_millis(20));
    };
    std::thread::sleep(Duration::from_secs(6));
    p.reply(IpcResponse::ok_with_data("late"));
    let resp = decode_response(client.join().unwrap().trim_end()).unwrap();
    assert!(resp.ok, "{resp:?}");
    assert_eq!(resp.data.as_deref(), Some("late"));
}
