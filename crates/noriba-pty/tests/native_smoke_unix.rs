//! v0.5.0-mac.1a: unix smoke test for `NativePty`.
//!
//! Compiled for macOS by `cargo check-mac` but NOT executed in mac.1a
//! (no macOS host). Running it on a real Mac is the first task of
//! v0.5.0-mac.2.
#![cfg(unix)]

use std::time::{Duration, Instant};

use noriba_pty::{NativePty, Pty, PtySpec};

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
        let n = pty.read(&mut buf).expect("read");
        out.extend_from_slice(&buf[..n]);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Drain whatever arrived between the last read and the exit flip.
    loop {
        let n = pty.read(&mut buf).expect("read");
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }

    assert!(!pty.is_alive(), "child should have exited within 10s");
    assert!(
        String::from_utf8_lossy(&out).contains("hi"),
        "expected `hi` in output, got {:?}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(pty.exit_status().and_then(|s| s.code), Some(3));
}
