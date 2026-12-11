use super::*;
use std::process::Command;

#[test]
fn the_current_process_is_alive() {
    let watch = watch_process(std::process::id()).expect("the own process can be watched");
    assert!(watch.alive());
    assert!(watch.alive());
}

#[test]
fn a_finished_process_is_not_alive() {
    #[cfg(windows)]
    let mut child = Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
    #[cfg(unix)]
    let mut child = Command::new("sh").args(["-c", "exit 0"]).spawn().unwrap();
    let pid = child.id();
    // Watched while it may still run, then reaped: the handle outlives the process (Windows).
    let early = watch_process(pid);
    child.wait().unwrap();
    // Not reaped on Unix would leave a zombie that `kill 0` still sees, so it is waited for first.
    if let Ok(late) = watch_process(pid) {
        assert!(!late.alive());
    }
    if let Ok(early) = early {
        #[cfg(windows)]
        assert!(!early.alive());
        #[cfg(unix)]
        let _ = early;
    }
}

#[test]
fn a_pid_that_cannot_exist_is_refused() {
    assert!(watch_process(0).is_err());
    assert!(watch_process(u32::MAX).is_err());
}
