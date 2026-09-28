//! Regression tests for `write_minidump` isolation. All tests that perform
//! in-process self-dumps must live in this dedicated binary, never in the lib
//! unit tests, because a self-dump suspends every other thread and can deadlock
//! on locks those threads hold (e.g. loader lock) when run concurrently with
//! ~380 other tests.
#![cfg(target_os = "windows")]

use std::sync::mpsc;
use std::time::{Duration, Instant};

use noriba_gui::crash::minidump::write_minidump;
use tempfile::TempDir;

#[test]
fn concurrent_write_minidump_calls_all_complete() {
    const THREADS: usize = 8;
    const DUMPS_PER_THREAD: usize = 5;
    const TOTAL: usize = THREADS * DUMPS_PER_THREAD;

    let dir = TempDir::new().unwrap();
    let (tx, rx) = mpsc::channel();
    for t in 0..THREADS {
        let tx = tx.clone();
        let base = dir.path().to_path_buf();
        std::thread::spawn(move || {
            for i in 0..DUMPS_PER_THREAD {
                let path = base.join(format!("t{t}-{i}.dmp"));
                tx.send(write_minidump(&path, None).is_ok()).ok();
            }
        });
    }
    drop(tx);

    // Wait with a deadline so a regression fails instead of hanging silently.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut completed = 0;
    while completed < TOTAL {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remaining) {
            Ok(ok) => {
                assert!(ok, "write_minidump failed under concurrency");
                completed += 1;
            }
            Err(_) => panic!("only {completed}/{TOTAL} concurrent minidumps completed within 60s"),
        }
    }
}

#[test]
fn write_minidump_with_no_exception_produces_mdmp_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("test.dmp");
    write_minidump(&path, None).expect("write_minidump should succeed");
    let bytes = std::fs::read(&path).unwrap();
    assert!(bytes.len() > 4);
    // MINIDUMP_SIGNATURE 'MDMP' (little-endian 0x504D444D)
    assert_eq!(&bytes[0..4], b"MDMP");
}
