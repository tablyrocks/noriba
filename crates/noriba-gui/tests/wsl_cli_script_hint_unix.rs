//! #444: the WSL `noriba-cli` script, run by a real sh with a stand-in for `noriba-cli.exe`.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

use noriba_gui::shell_integration::WSL_NORIBA_CLI;
use noriba_viewer::protocol::SANDBOX_HINT;

/// Write the script and a stand-in exe (an sh program with `body`) to `dir`, run `noriba-cli msg status`,
/// and return (exit code, stderr, the stand-in's call log).
fn run_script(dir: &Path, body: &str) -> (i32, String, String) {
    let script = dir.join("noriba-cli");
    fs::write(&script, WSL_NORIBA_CLI).unwrap();
    let exe = dir.join("fake-noriba-cli.exe");
    let log = dir.join("calls.log");
    fs::write(
        &exe,
        format!("#!/bin/sh\necho \"$*\" >> '{}'\n{body}\n", log.display()),
    )
    .unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    let out = Command::new("/bin/sh")
        .arg(&script)
        .args(["msg", "status"])
        .env("NORIBA_CLI", &exe)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        fs::read_to_string(&log).unwrap_or_default(),
    )
}

#[test]
fn an_exe_that_cannot_start_at_all_gets_the_hint_and_keeps_its_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stderr, calls) =
        run_script(dir.path(), "echo 'WSL ERROR: socket failed 1' >&2; exit 7");
    assert_eq!(code, 7);
    assert_eq!(
        stderr,
        format!("WSL ERROR: socket failed 1\n{SANDBOX_HINT}\n")
    );
    assert_eq!(calls, "msg status\n--version\n");
}

#[test]
fn an_exe_that_starts_and_fails_gets_no_hint() {
    let dir = tempfile::tempdir().unwrap();
    let body = "[ \"$1\" = --version ] && exit 0; echo 'noriba-cli: no passcode' >&2; exit 1";
    let (code, stderr, calls) = run_script(dir.path(), body);
    assert_eq!(code, 1);
    assert_eq!(stderr, "noriba-cli: no passcode\n");
    assert_eq!(calls, "msg status\n--version\n");
}

#[test]
fn a_successful_exe_is_not_probed() {
    let dir = tempfile::tempdir().unwrap();
    let (code, stderr, calls) = run_script(dir.path(), "exit 0");
    assert_eq!(code, 0);
    assert_eq!(stderr, "");
    assert_eq!(calls, "msg status\n");
}
