#![cfg(target_os = "windows")]

//! QA START-008: `noriba --shell login` on Windows refuses to start. The
//! process exits before any window is created, so it is safe to run the real
//! binary here (piped stdio, no GUI, no shell spawned).

use std::process::{Command, Stdio};

#[test]
fn shell_login_is_refused_on_windows_with_exit_code_2() {
    let output = Command::new(env!("CARGO_BIN_EXE_noriba"))
        .args(["--shell", "login"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run the noriba binary");

    assert_eq!(output.status.code(), Some(2), "exit code");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("noriba: --shell login is not available on this platform"),
        "stderr was: {stderr}"
    );
}
