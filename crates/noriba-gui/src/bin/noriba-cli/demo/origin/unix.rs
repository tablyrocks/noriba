//! Unix side of `origin`: `kill(pid, 0)` as the liveness probe.
//!
//! Limit, accepted for a rehearsal: a PID is only a number, so if the entry
//! ends and another process takes its PID within the controller's poll
//! interval (seconds) the watch keeps saying alive. The entry is a sibling of
//! the controller's tab under the same noriba, so the window is small.
//! `EPERM` means the process exists but belongs to someone else: alive.
//! `kill(pid, 0)` also succeeds for an unreaped zombie; that does not matter
//! here: the tab's shell reaps its job, and an orphan is reaped by init / launchd.

use std::io;

use super::OriginWatch;

struct Watch(libc::pid_t);

impl OriginWatch for Watch {
    fn alive(&self) -> bool {
        probe(self.0)
    }
}

fn probe(pid: libc::pid_t) -> bool {
    // SAFETY: signal 0 only checks that the process exists and may be
    // signalled; `pid` is positive (checked in `watch`), so it never names a
    // process group.
    let found = unsafe { libc::kill(pid, 0) } == 0;
    found || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

pub(super) fn watch(pid: u32) -> io::Result<Box<dyn OriginWatch>> {
    let pid = libc::pid_t::try_from(pid).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("process ID {pid} is out of range"),
        )
    })?;
    if !probe(pid) {
        return Err(io::Error::other(format!("process {pid} is not running")));
    }
    Ok(Box::new(Watch(pid)))
}
