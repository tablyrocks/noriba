//! The runner must never hang on a test binary that leaves children behind,
//! and must only kill what it spawned.

use std::time::{Duration, Instant};
use xtask::exec::{Cmd, Exit, run};

fn shell(script: &str) -> Cmd {
    if cfg!(windows) {
        Cmd::new("cmd").args(["/C", script])
    } else {
        Cmd::new("sh").args(["-c", script])
    }
}

#[test]
fn stdout_and_stderr_are_merged_and_exit_code_kept() {
    let out = run(&shell("echo out && echo err 1>&2 && exit 3")).unwrap();
    assert_eq!(out.exit, Exit::Code(3));
    assert!(out.text.contains("out"), "{}", out.text);
    assert!(out.text.contains("err"), "{}", out.text);
}

#[test]
fn grandchild_is_killed_after_timeout() {
    // The grandchild (ping / background sleep) inherits the output pipe; unless
    // the whole tree is killed the reader never sees EOF.
    let script = if cfg!(windows) {
        "start /b ping -n 120 127.0.0.1 && ping -n 120 127.0.0.1"
    } else {
        "sleep 120 & sleep 120"
    };
    let started = Instant::now();
    let out = run(&shell(script).timeout(Duration::from_secs(2))).unwrap();
    assert_eq!(out.exit, Exit::TimedOut);
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn leftover_grandchild_does_not_block_a_normal_exit() {
    let script = if cfg!(windows) {
        "start /b ping -n 120 127.0.0.1 && echo done"
    } else {
        "sleep 120 & echo done"
    };
    let started = Instant::now();
    let out = run(&shell(script).timeout(Duration::from_secs(60))).unwrap();
    assert_eq!(out.exit, Exit::Code(0));
    assert!(out.text.contains("done"));
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "took {:?}",
        started.elapsed()
    );
}
