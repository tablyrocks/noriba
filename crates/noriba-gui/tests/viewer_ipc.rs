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
            terminal: "t".into()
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
