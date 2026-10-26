#![cfg(target_os = "windows")]

//! `conpty.dll` silently falls back to the inbox conhost when `OpenConsole.exe` is
//! not next to it, so noriba must notice a missing host itself (v0.5.23, #124, Gate 2).
//! Own test binary: the load is once per process and must not go through
//! `ensure_for_tests()` here.

use noriba_pty::conpty::{self, Host, LoadError};
use std::fs;

#[test]
fn a_missing_openconsole_is_refused_by_load_and_reported_by_active_host() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("OpenConsole.exe");
    let dll = dir.path().join("conpty.dll");
    conpty::write_files(dir.path()).unwrap();
    fs::remove_file(&exe).unwrap();
    match conpty::load(dir.path()) {
        Err(LoadError::HostMissing(p)) => assert_eq!(p, exe),
        other => panic!("expected HostMissing, got {other:?}"),
    }
    assert_eq!(conpty::active_host(), Host::Inbox);

    conpty::write_files(dir.path()).unwrap();
    assert_eq!(conpty::load(dir.path()).unwrap(), dll);
    assert_eq!(conpty::active_host(), Host::Bundled(dll.clone()));
    fs::remove_file(&exe).unwrap();
    assert_eq!(conpty::active_host(), Host::HostMissing(dll.clone()));
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(conpty::active_host(), Host::Bundled(dll));
}
