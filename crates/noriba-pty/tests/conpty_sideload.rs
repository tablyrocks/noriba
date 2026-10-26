#![cfg(target_os = "windows")]

//! The bundled console host (v0.5.23, issue #124): the files are written once and
//! verified on every start, `conpty.dll` is loaded once per process, and a client
//! under that host receives the terminal's OSC 7501 reply (the inbox host drops it).

use noriba_pty::conpty::{self, Host, LoadError};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

const DLL: &[u8] = include_bytes!("../conpty/x64/conpty.dll");
const HOST: &[u8] = include_bytes!("../conpty/x64/OpenConsole.exe");

fn mtime(dir: &Path, name: &str) -> SystemTime {
    fs::metadata(dir.join(name)).unwrap().modified().unwrap()
}

#[test]
fn write_files_writes_both_files_once_and_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(fs::read(dir.path().join("conpty.dll")).unwrap(), DLL);
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
    let before = [
        mtime(dir.path(), "conpty.dll"),
        mtime(dir.path(), "OpenConsole.exe"),
    ];
    std::thread::sleep(std::time::Duration::from_millis(20));
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(
        [
            mtime(dir.path(), "conpty.dll"),
            mtime(dir.path(), "OpenConsole.exe")
        ],
        before
    );
    let leftovers: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temp files left behind: {leftovers:?}"
    );
}

#[test]
fn write_files_replaces_a_damaged_file() {
    let dir = tempfile::tempdir().unwrap();
    conpty::write_files(dir.path()).unwrap();
    fs::write(dir.path().join("OpenConsole.exe"), b"damaged").unwrap();
    conpty::write_files(dir.path()).unwrap();
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
}

#[test]
fn write_files_tolerates_a_concurrent_writer() {
    let dir = tempfile::tempdir().unwrap();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let p = dir.path().to_path_buf();
            std::thread::spawn(move || conpty::write_files(&p))
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }
    assert_eq!(fs::read(dir.path().join("conpty.dll")).unwrap(), DLL);
    assert_eq!(fs::read(dir.path().join("OpenConsole.exe")).unwrap(), HOST);
}

#[test]
fn load_after_the_host_is_loaded_reports_already_loaded() {
    let first = conpty::ensure_for_tests();
    let other = tempfile::tempdir().unwrap();
    conpty::write_files(other.path()).unwrap();
    match conpty::load(other.path()) {
        Err(LoadError::AlreadyLoaded(p)) => assert_eq!(p, first.join("conpty.dll")),
        other => panic!("expected AlreadyLoaded, got {other:?}"),
    }
    assert_eq!(
        conpty::active_host(),
        Host::Bundled(first.join("conpty.dll"))
    );
}
