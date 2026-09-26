//! v0.5.0-mac.1a: unix smoke test for `NativePty`.
//!
//! Compiled for macOS by `cargo check-mac` but NOT executed in mac.1a
//! (no macOS host). Running it on a real Mac is the first task of
//! v0.5.0-mac.2.
#![cfg(unix)]

use std::time::{Duration, Instant};

use noriba_pty::{NativePty, Pty, PtyError, PtySpec};

#[test]
fn native_pty_runs_sh_and_reports_exit_code() {
    let spec = PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), "echo hi; exit 3".into()],
        cols: 80,
        rows: 24,
        cwd: None,
    };
    let mut pty = NativePty::spawn(spec).expect("spawn /bin/sh");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while pty.is_alive() && Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(n) => out.extend_from_slice(&buf[..n]),
            // The reader thread has exited and its buffer is drained —
            // treat this as end-of-stream, same as the drain loop below.
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Drain whatever arrived between the last read and the exit flip.
    loop {
        match pty.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
    }

    assert!(!pty.is_alive(), "child should have exited within 10s");
    assert!(
        String::from_utf8_lossy(&out).contains("hi"),
        "expected `hi` in output, got {:?}",
        String::from_utf8_lossy(&out)
    );

    // `alive` may flip false before the waiter thread finishes storing the
    // exit status (the reader thread's EOF can race the waiter's
    // `child.wait()` return) — poll until it lands or the deadline passes.
    let mut exit_status = pty.exit_status();
    while exit_status.is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        exit_status = pty.exit_status();
    }

    assert_eq!(exit_status.and_then(|s| s.code), Some(3));
}
