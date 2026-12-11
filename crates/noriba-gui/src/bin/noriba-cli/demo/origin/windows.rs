//! Windows side of `origin`: a process handle that is polled, never waited on.
//!
//! The handle is opened once and kept: an open handle keeps the process
//! object, so the PID cannot be reused by another process while it is watched.

use std::io;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};

use super::OriginWatch;

struct Watch(HANDLE);

impl OriginWatch for Watch {
    fn alive(&self) -> bool {
        // SAFETY: `self.0` is a process handle opened with SYNCHRONIZE access
        // and not closed until `drop`; a zero timeout makes the call a poll
        // that never blocks.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by `OpenProcess`, is owned by this
        // value only and is closed exactly once, here. A failed close leaves
        // nothing to do.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub(super) fn watch(pid: u32) -> io::Result<Box<dyn OriginWatch>> {
    // SAFETY: plain value arguments; the returned handle is owned by `Watch`.
    // A process that has already exited and been released makes this fail.
    let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }
        .map_err(|e| io::Error::other(format!("cannot watch process {pid}: {e}")))?;
    Ok(Box::new(Watch(handle)))
}
