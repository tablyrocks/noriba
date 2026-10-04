use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::io::AsRawFd;

use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};

use crate::platform::{SingleInstanceGuard, SingleInstanceStatus};

pub struct SingleInstanceGuardImpl {
    file: std::fs::File,
}

impl Drop for SingleInstanceGuardImpl {
    fn drop(&mut self) {
        // SAFETY: `self.file` has an open, valid file descriptor during the lifetime of this guard.
        unsafe {
            let _ = libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

fn activate_instance_process(pid: libc::pid_t) {
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        #[allow(deprecated)]
        let options = NSApplicationActivationOptions::ActivateIgnoringOtherApps;
        let _ = app.activateWithOptions(options);
    } else {
        tracing::debug!(
            pid,
            "Single-instance target process not found or not an AppKit application"
        );
    }
}

pub fn acquire_single_instance_impl(key: &str) -> anyhow::Result<SingleInstanceStatus> {
    let lock_path = std::env::temp_dir().join(format!("noriba-instance-{key}.lock"));

    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)?;

    // SAFETY: `file` was opened successfully above, so its raw fd is valid.
    let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };

    if ret == 0 {
        // Lock acquired: record PID in lockfile.
        if let Err(e) = file.set_len(0).and_then(|_| {
            file.seek(SeekFrom::Start(0))?;
            writeln!(file, "{}", std::process::id())?;
            file.flush()
        }) {
            tracing::warn!(error = %e, "Failed to write PID to single-instance lockfile");
        }

        Ok(SingleInstanceStatus::Acquired(SingleInstanceGuard {
            _inner: SingleInstanceGuardImpl { file },
        }))
    } else {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) || err.raw_os_error() == Some(libc::EAGAIN)
        {
            if let Some(pid) = std::fs::read_to_string(&lock_path)
                .ok()
                .and_then(|content| {
                    content
                        .lines()
                        .next()
                        .and_then(|line| line.trim().parse::<libc::pid_t>().ok())
                })
            {
                activate_instance_process(pid);
            }
            Ok(SingleInstanceStatus::AlreadyRunning)
        } else {
            Err(err.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_macos_single_instance_lifecycle() {
        let test_key = format!("test_key_{}", std::process::id());
        let lock_path = std::env::temp_dir().join(format!("noriba-instance-{test_key}.lock"));

        let res1 = acquire_single_instance_impl(&test_key).expect("first acquire succeeds");
        let guard = match res1 {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunning => panic!("first acquire should succeed"),
        };
        assert!(lock_path.exists(), "Lockfile should exist while acquired");

        let res2 = acquire_single_instance_impl(&test_key).expect("second check succeeds");
        match res2 {
            SingleInstanceStatus::AlreadyRunning => {}
            SingleInstanceStatus::Acquired(_) => {
                panic!("second acquire should report already running")
            }
        }

        drop(guard);
        assert!(
            lock_path.exists(),
            "Lockfile should remain on disk after drop"
        );

        let res3 = acquire_single_instance_impl(&test_key).expect("third acquire succeeds");
        let guard3 = match res3 {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunning => {
                panic!("third acquire after drop should succeed")
            }
        };

        // Clean up test file after test completes
        drop(guard3);
        let _ = std::fs::remove_file(&lock_path);
    }
}
