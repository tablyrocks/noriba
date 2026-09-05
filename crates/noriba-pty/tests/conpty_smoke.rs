#![cfg(target_os = "windows")]

use noriba_pty::{Pty, PtySpec, WindowsPty};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn conpty_spawns_powershell_and_reads_some_output_within_timeout() {
    let spec = PtySpec {
        exe: PathBuf::from("powershell.exe"),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            "Write-Output HELLO_NORIBA".into(),
        ],
        cols: 80,
        rows: 24,
    };
    let mut pty = WindowsPty::spawn(spec).expect("spawn should succeed");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut accumulated = Vec::new();
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) => thread::sleep(Duration::from_millis(50)),
            Ok(n) => {
                accumulated.extend_from_slice(&buf[..n]);
                if String::from_utf8_lossy(&accumulated).contains("HELLO_NORIBA") {
                    return;
                }
            }
            Err(_) => break,
        }
    }
    let s = String::from_utf8_lossy(&accumulated);
    panic!(
        "Expected 'HELLO_NORIBA' in ConPTY output within 5s; got: {}",
        s
    );
}
