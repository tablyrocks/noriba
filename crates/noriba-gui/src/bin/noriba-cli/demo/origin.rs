//! Is the process that started the rehearsal still there? (#370)
//!
//! The entry command (`demo sdd`) can die without cleaning up: its tab is
//! closed (the ConPTY it and its children are attached to goes with it) or it
//! is killed hard (Task Manager, `kill -9`, a crash). The controller runs in a
//! tab of its own that noriba started, so it survives that and would play the
//! whole scenario with nobody watching. It therefore watches the entry the way
//! the agents watch the controller, and cleans up itself when the entry is gone.

use std::io;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
use self::unix as imp;
#[cfg(windows)]
use self::windows as imp;

/// A process that is being watched.
pub(crate) trait OriginWatch {
    /// False once the process has ended. Cheap and non-blocking.
    fn alive(&self) -> bool;
}

/// Starts watching `pid`. `Err` when it cannot be watched, which includes a
/// process that is already gone, and a PID that no process can have (0, or one
/// above what the OS allows).
pub(crate) fn watch_process(pid: u32) -> io::Result<Box<dyn OriginWatch>> {
    if pid == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "process ID 0 is not a process",
        ));
    }
    imp::watch(pid)
}

#[cfg(test)]
mod tests;
