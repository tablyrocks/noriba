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
    // A reaped PID is gone, so a late watch is refused on Unix; on Windows it may still open.
    let late = watch_process(pid);
    #[cfg(unix)]
    assert!(late.is_err());
    #[cfg(windows)]
    if let Ok(late) = late {
        assert!(!late.alive());
    }
    // The early watch was taken while the child ran or was an unreaped zombie (`kill 0`
    // succeeds) and, on Windows, std's `Child` holds the handle: it is Ok on both OSes.
    assert!(!early.expect("the early watch is Ok").alive());
}

#[test]
fn a_pid_that_cannot_exist_is_refused() {
    assert!(watch_process(0).is_err());
    assert!(watch_process(u32::MAX).is_err());
}

/// `kill(pid, 0)` on a process of another user says EPERM: it exists, so it is alive.
#[cfg(unix)]
#[test]
fn a_process_of_another_user_is_alive() {
    // SAFETY: `geteuid` takes no arguments and cannot fail.
    if unsafe { libc::geteuid() } == 0 {
        // Root may signal anything, so EPERM cannot happen.
        return;
    }
    // Process 1 (init / launchd) belongs to root.
    let watch = watch_process(1).expect("EPERM is not a missing process");
    assert!(watch.alive());
}
